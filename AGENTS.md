# Contributing to Rally

These instructions apply to people and coding agents. See [README.md](README.md) for features and setup.

Rally is a Discord bot that helps a group plan events. One instance serves many servers. The goal is a small, reliable bot that is simple to run and maintain.

Rally runs on [Blood](https://github.com/anomalyco/blood) 0.0.25. The Docker image and CI build only the Blood code. The Rust sources in `src/` are the reference for the Blood port.

Stack: Blood, [discord.blood](https://github.com/infinitytmbots/discord.blood) 0.5.1, PostgreSQL 18 with `sql.pg`, `time`, and `http`.

See [maintenance notes](docs/maintenance.md) for dependency and deployment details.

## Layout

Blood (namespace `rally`; tests are in sibling `*_tests.blood` files):

- `package.blood`, `package.lock`: Dependencies and capabilities.
- `src/main.blood`: Startup, Discord event routing, and the per-event database layer.
- `src/config.blood`: Environment variables.
- `src/event.blood`, `src/rsvp.blood`, `src/settings.blood`: Domain types.
- `src/ids.blood`: Discord ID conversion for Postgres.
- `src/zone.blood`: Timezones.
- `src/component_id.blood`: Button IDs.
- `src/commands/`: Slash commands and the **Add to calendar** message command.
- `src/event_form.blood`: Form fields, validation, and restart-safe form state.
- `src/retry.blood`: In-memory cache for invalid creation drafts.
- `src/manage.blood`: Manage, Edit, and Cancel handlers.
- `src/interaction_events.blood`: RSVP handler and shared event lookup and refresh.
- `src/calendar.blood`: `.ics` and Google Calendar exports.
- `src/logging.blood`: JSON logs and Discord notices.
- `src/discord_actions.blood`: The Discord requests of the scheduler.
- `src/scheduler.blood`: Reminders, event jobs, thread setup, and the poll loop.
- `src/db/pool.blood`: Pool limits.
- `src/db/settings.blood`, `src/db/events.blood`, `src/db/rsvps.blood`: Queries and scheduler claims.
- `src/db/convert.blood`: Timestamp conversion.
- `src/db/migrate.blood`: Startup migrations. It repeats `migrations/*.sql`.
- `src/db/baseline.blood`: One-time switch from SQLx. Delete it after production has switched.
- `src/web.blood`: Web server, `/health`, and the bot run next to them.
- `src/health.blood`: Database check of `/health`, with a pool of one connection.
- `src/gateway_status.blood`: Gateway state of `/health`.
- `src/homepage.blood`: Homepage, invite link, permissions, and icon. It holds the only copy of the HTML and the SVG.

Rust reference:

- `src/main.rs`: Startup, shared state, and Discord event wiring.
- `src/config.rs`: Environment variables.
- `src/commands/`: Slash commands.
- `src/calendar.rs`: **Add to calendar** button, message command, and `.ics` export.
- `src/interactions/`: Button and modal handlers, routed by custom ID.
- `src/db/`: Domain types, SQLx queries, and scheduler claims.
- `src/render.rs`: Embed and button builders.
- `src/timeparse.rs`: Date and duration parsers.
- `src/scheduler.rs`: Reminders and event jobs.
- `src/health.rs`: Web server, `/health`, and the `healthcheck` subcommand.
- `src/homepage.rs`: Homepage, invite link, and icon. Its content is now in `src/homepage.blood`, so the Rust code no longer compiles.
- `assets/avatar.png`: Discord app icon, a square export of the icon in `src/homepage.blood`.
- `migrations/`: Database schema.
- `.sqlx/`: Offline query metadata for builds without a database.

## Design rules

- State must survive restarts. Buttons, modals, and scheduled jobs must work after a redeploy.
- Route all buttons through the global interaction handler by custom ID, for example `rsvp:{event_id}:going`. Do not use collectors, because they do not survive restarts.
- Every server has its own settings and events. Scope all queries for commands and buttons by server.
- The scheduler polls every 30 seconds. The jobs come from event columns, not from a jobs table. Each job claims rows with `FOR UPDATE SKIP LOCKED` and sets its marker column in the same transaction, so a job runs only once.
- Rally uses only the `GUILDS` intent. Do not add privileged intents.
- `/health` must return `200` only when the gateway is connected and the database responds.
- Keep `render.rs` and `timeparse.rs` free of Discord API and database calls, so unit tests can cover them directly.

## Conventions

- Use `blood guide`, `blood map --sig`, and `blood show --docs` before you write Blood.
- Put each `provide` in `main` or in a test.
- Do not print the token or the database URL.
- Use Discord ID types in the code and `i64` in PostgreSQL. Convert with `encode_snowflake` and `decode_snowflake`.
- Add a new migration for each schema change, in `migrations/` and in `src/db/migrate.blood`. Do not edit a migration that is on `master`.
- To run several queries in one transaction, wrap the calls in `sql.tx` and `provide { sql.InTx(tx.id()) }`. A query that locks a row needs this.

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

A merge to `master` is a production deploy. When the CI job on `master` publishes the image to GHCR, Coolify reads it and deploys it. No one edits Coolify or starts the deployment by hand.

- Merge only what is ready for production. There is no step between the merge and the deploy.
- Keep the contract with Coolify: the image name and tags that CI publishes, `/bot` as the entry point, `/bot healthcheck`, port `8080`, and the `DISCORD_TOKEN` and `DATABASE_URL` variables.

## Pull requests

- Branch from `master` and open a pull request against `master`. Only the repository owner can push directly to `master`. All other changes must go through a pull request.
- The `checks` CI job must pass before a pull request can merge.
- Pull requests merge with squash merge only. Write the pull request title as the commit subject: short, imperative, and specific.
- Keep each pull request to one change. Add or update tests for behavior changes.
- Update README.md when you change commands, configuration, or setup. Update this file when you change the layout, design rules, or checks.
- Do not commit secrets, `.env` files, or generated artifacts such as screenshots.
