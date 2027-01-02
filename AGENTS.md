# Contributing to Rally

These instructions apply to people and coding agents. See [README.md](README.md) for features and setup.

Rally is a Discord bot that helps a group plan events. One instance serves many servers. The goal is a small, reliable bot that is simple to run and maintain.

Rally runs on [Blood](https://github.com/anomalyco/blood) 0.0.30, a new language that is still pre-alpha. Do not guess its syntax or its library functions. See [Look things up](#look-things-up).

Stack: Blood, [discord.blood](https://github.com/infinitytmbots/discord.blood) 0.7.1, PostgreSQL 18 with `sql.pg`, `time`, `http`, and [blood-web](https://github.com/anomalyco/blood-web) (HTML rendering only).

See [maintenance notes](docs/maintenance.md) for dependency and deployment details.

## Layout

All code is in the namespace `rally`. Tests are in sibling `*_tests.blood` files.

- `package.blood`, `package.lock`: Dependencies and capabilities.
- `src/main.blood`: Startup, Discord event routing, and the database layer for each event.
- `src/config.blood`: Environment variables.
- `src/event.blood`, `src/rsvp.blood`, `src/settings.blood`: Domain types.
- `src/ids.blood`, `src/zone.blood`: Discord ID conversion and timezones.
- `src/commands/`: Slash commands and the **Add to calendar** message command.
- `src/interactions/`: Button IDs and handlers, the event form, and the drafts for **Try again**.
- `src/render.blood`: Event embeds and buttons.
- `src/calendar.blood`: `.ics` and Google Calendar exports.
- `src/timeparse.blood`: Date and duration parsers.
- `src/scheduler.blood`: Reminders, event jobs, thread setup, and the poll loop.
- `src/discord_actions.blood`: Discord requests that the scheduler and the handlers share. Tests replace this service.
- `src/logging.blood`: JSON logs and Discord notices.
- `src/db/`: Connection pool, migrations, queries, and scheduler claims.
- `src/web/`: Web server, homepage, `/health`, and the gateway state.
- `scripts/smoke-image.sh`: Startup tests for the Docker image.
- `assets/avatar.png`: Discord app icon, a square export of the icon in `src/web/homepage.blood`.

## Design rules

- State must survive restarts. Buttons, modals, and scheduled jobs must work after a redeploy.
- Route all buttons through the global interaction handler by custom ID, for example `rsvp:{event_id}:going`. Do not wait for a click or a form in memory, because that does not survive restarts.
- Do not trust the state in a form ID or a button ID. It passes through the user's Discord client. Check permissions, the server, and the channel again when it comes back.
- Every server has its own settings and events. Scope all queries for commands and buttons by server.
- The scheduler polls every 30 seconds. The jobs come from event columns, not from a jobs table. Each job claims rows with `FOR UPDATE SKIP LOCKED` and sets its marker column in the same transaction, so a job runs only once.
- Rally uses only the `GUILDS` intent. Do not add privileged intents.
- `/health` must return `200` only when the gateway is connected, the task pool can run concurrent work, and the database responds.
- Keep `render.blood`, `calendar.blood`, and `timeparse.blood` free of Discord requests and database calls, so unit tests can cover them directly.
- The pool has 5 connections. Do not call `setup_thread`, `post_thread_event`, or `refresh_event_posts` inside your own transaction. That can block the pool.

## Conventions

- Declare what a function uses in `needs` and how it fails in `fails`. Give each error type its own arm where the log needs the detail.
- Put each `provide` in `main` or in a test. The exceptions are the named helpers in `main.blood` that give the database to a handler or the scheduler, because `sql.Db` does not cross into another thread.
- A trap stops the whole bot. Use `get_view`, checked conversions, and saturating arithmetic for user input.
- Do not log the token, the database URL, or form text.
- Use Discord ID types in the code and `i64` in PostgreSQL. Convert with `encode_snowflake` and `decode_snowflake`.
- Bind every SQL value with `sql"... $value"`.
- To run several queries in one transaction, wrap the calls in `sql.tx` and `provide { sql.InTx(tx.id()) }`. A query that locks a row needs this.
- Add a new migration to `src/db/migrate.blood` for each schema change, and its checksum to `scripts/fixtures/migration-checksums.txt`. Do not edit a migration that is on `master`.
- Test handlers with `discord.Fake` and a real PostgreSQL database. Always assert the outcome, for example `is .Handled`, because a failed handler does not fail the test.

### Look things up

- `blood guide list` lists the language topics. `blood guide std` lists the standard library.
- `blood map --sig 'discord.Context.*'` shows signatures. `blood show --docs NAME` shows one item.
- Read the skills at the pinned versions: [Blood](https://github.com/anomalyco/blood/blob/v0.0.30/skills/blood/SKILL.md) and [discord.blood](https://github.com/infinitytmbots/discord.blood/blob/v0.7.1/skills/discord-blood/SKILL.md).

## Set up

Use [mise](https://mise.jdx.dev) on the host. Do not use Docker for development. [`mise.toml`](mise.toml) pins Blood and PostgreSQL, sets the database environment, and defines the tasks below. Blood needs Clang 16 or newer.

```sh
mise trust
mise install
mise run db:setup
```

| Task | Purpose |
|---|---|
| `mise run db:setup` | Start PostgreSQL and create the database. |
| `mise run db:start` | Start PostgreSQL. The first run creates the cluster. |
| `mise run db:stop` | Stop PostgreSQL. |
| `mise run deps` | Fetch the locked Blood packages. |
| `mise run check` | Run all required checks. |
| `mise run build` | Build the release binary as `./rally`. |
| `mise run dev` | Run the bot with the settings from `.env`. |

The database cluster is in `.postgres/` in the checkout. It uses trust authentication and listens only on `127.0.0.1`. To start over, run `mise run db:stop`, delete `.postgres/`, and run `mise run db:setup`. Delete a cluster from another PostgreSQL major version before you start.

Each checkout and worktree has its own cluster on a port from the checkout path. Run `mise trust`, then `mise run db:setup`, in each new worktree.

### Run the bot

Copy `.env.example` to `.env` and set `DISCORD_TOKEN`. Then run `mise run dev`. Use a test Discord application.

## Checks

All of these must pass before you commit. `mise run check` runs them. The database tests need `DATABASE_URL`, and a user that can create databases:

```sh
blood check
blood lint
blood test
```

CI runs the same checks and builds the Docker image. See [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## Deployment

A merge to `master` is a production deploy. After CI on `master` publishes the image to GHCR, the `deploy` job runs `scripts/deploy-coolify.sh`. It pins the image digest in Coolify, starts the rollout, and checks `/health`. No one edits Coolify or starts the deployment by hand.

- Merge only what is ready for production. There is no step between the merge and the deploy.
- Keep the contract with Coolify: the image name that CI publishes, the digest pin and `/bot healthcheck` readiness check that the `deploy` job sets, `/bot` as the entry point, `/bot healthcheck`, port `8080`, the `DISCORD_TOKEN` and `DATABASE_URL` variables, and `--pids-limit 1024` or higher. Blood needs task-pool carriers for timeouts; lower pids limits break timed database and Discord calls.

## Pull requests

- Branch from `master` and open a pull request against `master`. Only the repository owner can push directly to `master`. All other changes must go through a pull request.
- The `checks` CI job must pass before a pull request can merge.
- Pull requests merge with squash merge only. Write the pull request title as the commit subject: short, imperative, and specific.
- Keep each pull request to one change. Add or update tests for behavior changes.
- Update README.md when you change commands, configuration, or setup. Update this file when you change the layout, design rules, or checks.
- Do not commit secrets, `.env` files, or generated artifacts such as screenshots.
