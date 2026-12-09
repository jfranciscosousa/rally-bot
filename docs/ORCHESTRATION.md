# Rally: build in slices with agents

This guide is for one orchestrator agent and several worker agents. The orchestrator plans, dispatches, and merges. The workers each build one slice.

## Principles

1. **Stub first.** Slice S0 creates every module, type, and function signature, with `todo!()` bodies. The code is the contract. Later slices fill in bodies and do not change the signatures.
2. **File ownership.** Each slice owns a fixed set of files. A worker must not edit files outside that set. If a worker needs a contract change, the worker stops and reports it.
3. **Small briefs.** A worker gets only its slice brief, `AGENTS.md`, and the files it owns. A worker does not read `PLAN.md` or the full repo.
4. **Waves.** Slices in the same wave run in parallel, each in its own worktree. A wave starts only after the previous wave is merged.
5. **Short reports.** A worker report has a maximum of 10 lines. The orchestrator does not read full diffs. A separate review agent reads them.

## Repository files for agents

These files are created in S0:

| File | Purpose | Size limit |
|---|---|---|
| `AGENTS.md` | Conventions, commands, gates, ownership rules | 80 lines |
| `docs/PLAN.md` | Full spec (for the orchestrator and reviewers only) | n/a |
| `docs/slices/SNN-name.md` | One brief per slice (template below) | 120 lines |
| `docs/slices/STATUS.md` | Slice table: state, branch, PR URL, notes | n/a |
| `docker-compose.yml` | Local Postgres for development and `sqlx::test` | n/a |

### `AGENTS.md` content (summary)

- Stack and the module map (one line per module).
- Errors: `anyhow` in handlers, `thiserror` in `db/` and `timeparse`. No `unwrap()` outside tests.
- Discord IDs: `i64` in the DB, serenity ID types in the code. Convert in `db/`.
- Gates (each must pass before a PR):
  ```
  cargo fmt --check
  cargo clippy --all-targets --message-format short -- -D warnings
  cargo test
  cargo sqlx prepare --check
  ```
- Context rules for workers:
  - Find symbols with `ast-grep` or `rg`. Read files with offset and limit. Do not read the whole repo.
  - Use `--message-format short` for cargo output. Do not paste full build logs into reports.
  - Do not edit files outside your slice. Request contract changes in your report.
- `sqlx::test` creates a separate database for each test, so all worktrees can share one local Postgres server.

## Slice graph

```
Wave 0:  S0 skeleton + contracts
            │
Wave 1:  S1 timeparse   S2 render   S3 db   S4 health+docker
            │              │          │
Wave 2:  S5 /settings   S6 /event create   S7 scheduler
                           │
Wave 3:           S8 RSVP + /events   S9 manage (edit/cancel)
                           │
Wave 4:           S10 deploy (with the human)
```

## Slices

Each row lists the slice, its owned files, its dependencies, and its acceptance criteria. The full brief for each slice goes into `docs/slices/` (template below).

| Slice | Owns | Needs | Acceptance |
|---|---|---|---|
| **S0 Skeleton** | Everything at first: `Cargo.toml`, `src/**` stubs, `migrations/0001_init.sql`, `AGENTS.md`, `docs/`, CI, `docker-compose.yml`, `.env.example` | — | Builds. Gates pass. The bot connects and registers an empty command set in the guild. Every module from the plan exists with signatures and `todo!()`. The interaction router matches the `rsvp:`, `manage:`, `edit:`, `cancel:`, and `retry:` prefixes and calls handler stubs in separate files. |
| **S1 Time parsing** | `src/timeparse.rs` | S0 | Unit tests: relative and absolute input, timezones, DST change days, past dates rejected, durations (`2h`, `90m`, empty). |
| **S2 Render** | `src/render.rs` | S0 | Pure functions build the embed and the button rows for all states (scheduled, ended, cancelled). Tests: truncation to 20 names plus "+N more", disabled buttons. |
| **S3 DB layer** | `src/db/**`, `.sqlx/` | S0 | All queries from the plan, including the scheduler claim queries with `FOR UPDATE SKIP LOCKED`. `sqlx::test` tests: RSVP upsert, claim idempotency, the skip-late reminder rule. |
| **S4 Health and Docker** | `src/health.rs`, `Dockerfile`, `.dockerignore` | S0 | `GET /health` reports gateway and DB status. The `healthcheck` subcommand works. The musl `scratch` image builds and is smaller than 25 MB. |
| **S5 /settings** | `src/commands/settings.rs` | S3 | Admin-only command. Timezone autocomplete. Shows the current settings with no options. |
| **S6 /event create** | `src/commands/event.rs`, `src/interactions/retry.rs` | S1, S2, S3 | Slash options, the modal, parse errors with a Try again button that reopens a prefilled modal, the post, the thread, and the creator added as Going. Failure handling as in the plan. |
| **S7 Scheduler** | `src/scheduler.rs` | S2, S3 | The reminder, ended, archive, and thread retry jobs. One Tokio task, a 30-second poll. Tests use S3 queries with a fake Discord sender trait. |
| **S8 RSVP and /events** | `src/interactions/rsvp.rs`, `src/commands/events.rs` | S6 | Buttons update the embed with `UpdateMessage`. Going and Maybe users join the thread. `/events` lists upcoming events. |
| **S9 Manage** | `src/interactions/manage.rs` | S6 | The permission check (creator or Administrator). Edit reopens the prefilled modal, posts the time change notice, and resets the reminder. Cancel archives and locks the thread. |
| **S10 Deploy** | Coolify config, `README.md` | All | Deployed on Coolify with Postgres. The health check is green. Smoke test in `#bot-test`. Needs the human for the token and the Coolify UI. |

S8 and S9 can run in parallel because S0 already put the router arms and the handler files in place.

## Slice brief template

```markdown
# SNN: <name>

## Goal
<one or two sentences>

## Spec
<only the part of PLAN.md that this slice needs, pasted in full>

## You own
- <files>

## Contracts you use (do not change)
- <function signatures from other modules, pasted in full>

## Out of scope
- <things the next slices do>

## Acceptance
- <testable criteria>
- All gates from AGENTS.md pass.

## Report (10 lines maximum)
PR <URL>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
```

The brief must paste the spec and the contracts in full, so the worker does not need to open `PLAN.md` or other modules.

## Orchestrator procedure

1. **Repo:** local checkout at `~/Projects/rally-bot` with a private GitHub remote. Workers commit on their branch and report the branch and head SHA instead of a PR URL. The orchestrator merges into `master` locally. Local Postgres for Rally: `postgres://postgres@127.0.0.1:5433/rally` (trust auth). Docker is not installed. If Postgres is down, start it with `pg_ctl -D ~/.local/share/postgres-rally -o "-p 5433 -k /tmp -c listen_addresses=127.0.0.1" -l ~/.local/share/postgres-rally/server.log start`.
2. **S0:** run it as one worker on a strong model. This slice sets every contract, so the orchestrator reviews the full S0 diff personally. This is the only full review the orchestrator does.
3. **After S0 merges:** write the briefs for S1–S10 from the merged signatures, then commit them.
4. **For each wave:**
   1. Start one worker per slice with `isolation: worktree`. Branch name: `fs/rally-sNN-<name>`.
   2. When a worker reports, start a **new review agent** for that PR. Give it only the brief and the PR URL. The review agent returns findings, not fixes.
   3. Fix small findings yourself. Send large findings back as a new worker task.
   4. Merge in slice-number order. Rebase the remaining branches if necessary. `.sqlx/` files have one file per query hash, so conflicts are rare.
   5. Update `docs/slices/STATUS.md`.
5. **Contract change requests:** the orchestrator decides. If a change is accepted, the orchestrator makes it on `master` before the next wave starts and updates the affected briefs.

### Orchestrator context rules

- Keep only `docs/PLAN.md`, `STATUS.md`, and the current worker reports in context.
- Do not read worker diffs. Read the review agent results.
- Do not poll workers. Wait for the completion notice.

## Model choice

| Slices | Model class | Why |
|---|---|---|
| S0, S6, S9 | Strongest | Contracts, async Discord flows, edge cases |
| S3, S7, S8 | Strong | SQL correctness, concurrency |
| S1, S2, S4, S5 | Fast or cheap | Pure functions or small, well-specified tasks |
| Reviews | Strong, other provider if available | A second opinion finds different problems |

## Kickoff prompt for the orchestrator thread

```
You are the orchestrator for Rally, a Rust Discord bot.
Read docs/PLAN.md and ORCHESTRATION.md. Follow ORCHESTRATION.md exactly.
Start with S0: write its brief, run it as one worker in a worktree, and review the full diff yourself.
Then write the S1–S10 briefs and run the waves. Keep your context small: read reports and review results, not diffs.
Stop and ask me before S10, and when a slice needs a token, a secret, or a Coolify action.
```
