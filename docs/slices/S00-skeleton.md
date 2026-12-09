# S00: Skeleton and contracts

## Goal

Create the full project skeleton. Every module, type, and public function signature from `docs/PLAN.md` must exist. Bodies that later slices implement contain `todo!()`. The code is the contract for all later slices, so design the signatures with care.

You are the only slice that reads `docs/PLAN.md` in full. Read it first.

## Environment facts

- Local Postgres for development and tests: `postgres://postgres@127.0.0.1:5433/rally` (trust auth, no password). `sqlx::test` can create test databases on this server.
- Docker is NOT installed on this machine. Write `docker-compose.yml` for other machines, but do not try to run it.
- `sqlx-cli` is being installed with `cargo install` at the start of this slice. If `cargo sqlx` is not available yet, wait for it (check `/tmp/sqlx-install.log`). Do not start a second install.
- There is no Git remote. Commit on your branch. Do not push.

## You own

Everything in the repo, except `docs/PLAN.md` and `docs/ORCHESTRATION.md` (do not edit them).

## Deliverables

1. `Cargo.toml`: crates from the "Stack" table in the plan, latest stable versions. Use `rustls`, no OpenSSL. Release profile as in the plan. Edition 2024.
2. `migrations/0001_init.sql`: the full schema from the plan.
3. `src/` with the module layout from the plan:
   - `main.rs`: parse config, init `tracing` (JSON), connect the pool, run migrations, start the poise framework, the health server, and the scheduler task. Register commands in the guild from `GUILD_ID`. Support a `healthcheck` subcommand (stub body is OK).
   - `config.rs`: implemented (not a stub). Env vars from the plan.
   - Shared poise `Data` struct (pool, config, the in-memory "Try again" cache for modal input, the gateway-connected flag for health) and an `Error` type alias.
   - `interactions/mod.rs`: implemented router. It matches the custom ID prefixes `rsvp:`, `manage:`, `edit:`, `cancel:`, `retry:` and calls one handler function per prefix in `rsvp.rs`, `manage.rs`, `retry.rs` (stubs). Hook it into the poise event handler for `InteractionCreate` component interactions. Put custom ID build and parse helpers here, implemented and unit-tested.
   - `commands/settings.rs`, `commands/event.rs`, `commands/events.rs`: poise command functions with their real options and permission attributes. Bodies are stubs. Register all three.
   - `timeparse.rs`, `render.rs`, `db/{mod,settings,events,rsvps}.rs`, `scheduler.rs`, `health.rs`: domain types (for example, `Event`, `EventStatus`, `RsvpStatus`, `GuildSettings`, `NewEvent`), plus signatures with `todo!()` bodies and doc comments that state the expected behavior.
   - `scheduler.rs`: define a small trait for the Discord actions that the scheduler needs (post in a thread, edit the event message, archive a thread, create a thread). Production code uses serenity `Http`. Tests can use a fake.
4. `AGENTS.md`: follow the "AGENTS.md content" section of `docs/ORCHESTRATION.md`, with these changes: local Postgres on port 5433 (no Docker), no Git remote. Maximum 80 lines.
5. `.env.example`, `docker-compose.yml`, `.github/workflows/ci.yml` (the gates, with a Postgres service container).
6. `.sqlx/`: commit the offline query data. With stubs there may be no queries yet. That is OK.

## Rules

- `#![allow(dead_code)]` or `unused` allowances are OK only on stub modules, with a comment that the next slices remove them.
- Do not implement stub bodies. Later slices own them. Exception: `config.rs`, the router, the custom ID helpers, and the wiring in `main.rs`.
- Keep signatures realistic: async where Discord or the DB is used, `Result` with clear error types.

## Acceptance

- `cargo build` succeeds.
- All gates from `AGENTS.md` pass (`fmt`, `clippy -D warnings`, `test`, `sqlx prepare --check`).
- `DATABASE_URL=... cargo run` without a token fails with a clear config error, not a panic.
- One commit (or a few clean commits) on your branch.

## Report (10 lines maximum)

Branch <name>, head <SHA>, gates <pass/fail>.
Module and contract summary (5 lines maximum).
Deviations from the plan: <none or list>.
