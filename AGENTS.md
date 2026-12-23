# Contributing to Rally

These instructions apply to people and coding agents. See [README.md](README.md) for features and setup.

Rally is a Discord bot that helps a group plan events. One instance serves many servers. The goal is a small, reliable bot that is simple to run and maintain.

Stack: Rust 2024, poise and Serenity, PostgreSQL and SQLx, Tokio, axum, native TLS for Discord, and rustls for SQLx.

See [maintenance notes](docs/maintenance.md) for dependency and deployment details.

## Layout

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
- `src/homepage.rs`, `src/homepage.html`, and `src/favicon.svg`: Homepage, invite link, and icon.
- `assets/avatar.png`: Discord app icon, a square export of `src/favicon.svg`.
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

- Use `anyhow` in handlers. Use `thiserror` in `db/`, `config`, and `timeparse`.
- Do not use `unwrap()` outside tests.
- Use Serenity types for Discord IDs and `i64` in PostgreSQL. Convert at the `db/` boundary.
- Use compile-time checked SQLx queries (`query!` and `query_as!`).
- Add a new migration for each schema change. Do not edit a migration that is on `master`.
- Use `--message-format short` for Cargo output.

## Set up

Use [mise](https://mise.jdx.dev) on the host. Do not use Docker for development. [`mise.toml`](mise.toml) pins Rust, PostgreSQL, and the SQLx CLI, sets the database environment, and defines the tasks below.

1. Install mise and [activate it in your shell](https://mise.jdx.dev/getting-started.html).
2. In the checkout, trust the config and install the tools:

   ```sh
   mise trust
   mise install
   ```

3. Create and start the local database, then apply the migrations:

   ```sh
   mise run db:setup
   ```

| Task | Purpose |
|---|---|
| `mise run db:setup` | Start PostgreSQL, create the database, and apply migrations. |
| `mise run db:start` | Start PostgreSQL. The first run creates the cluster. |
| `mise run db:stop` | Stop PostgreSQL. |
| `mise run check` | Run all required checks. |
| `mise run dev` | Run the bot with the settings from `.env`. |

The database cluster is in `.postgres/` in the checkout. It uses trust authentication and listens only on `127.0.0.1`. To start over, run `mise run db:stop`, delete `.postgres/`, and run `mise run db:setup`.

Without shell activation, prefix commands with `mise exec --`, for example `mise exec -- cargo test`.

### Worktrees

Each checkout and worktree has its own cluster. mise derives the PostgreSQL port from the checkout path, so clusters in different worktrees can run at the same time. Run `mise trust`, then `mise run db:setup`, in each new worktree. Run `mise exec -- printenv PGPORT` to see the port. If the port is in use, set `PGPORT` and `DATABASE_URL` in `mise.local.toml`.

Do not point two worktrees at the same cluster. The `#[sqlx::test]` test database names depend only on the test path, so test runs at the same time on one cluster interfere with each other.

### Run the bot

Copy `.env.example` to `.env` and set `DISCORD_TOKEN`. Then run `mise run dev`. mise loads `.env`, and values in `.env` override the defaults in `mise.toml`. Use a test Discord application, or stop the deployed bot while you run a local instance with the same token.

## Checks

All of these must pass before you commit. `mise run check` starts the database and runs them all:

```sh
cargo fmt --check
cargo clippy --all-targets --message-format short -- -D warnings
cargo test
cargo sqlx prepare --check
```

If you add or change a query, run `cargo sqlx prepare` and commit the changes in `.sqlx/`.

CI runs the same checks and builds the Docker image. See [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## Pull requests

- Branch from `master` and open a pull request against `master`. Only the repository owner can push directly to `master`. All other changes must go through a pull request.
- The `checks` CI job must pass before a pull request can merge.
- Pull requests merge with squash merge only. Write the pull request title as the commit subject: short, imperative, and specific.
- Keep each pull request to one change. Add or update tests for behavior changes.
- Update README.md when you change commands, configuration, or setup. Update this file when you change the layout, design rules, or checks.
- Do not commit secrets, `.env` files, or generated artifacts such as screenshots.
