# Contributing to Rally

These instructions apply to people and coding agents. See [README.md](README.md) for features and setup.

Rally is a Discord bot that helps a group plan events. One instance serves many servers. The goal is a small, reliable bot that is simple to run and maintain.

Stack: Rust 2024, poise and Serenity, PostgreSQL and SQLx, Tokio, axum, and rustls.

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
- `src/homepage.rs` and `src/homepage.html`: Homepage and invite link.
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

1. Install Rust 1.94 or later and PostgreSQL.
2. Install the SQLx CLI. CI uses version 0.9.1:

   ```sh
   cargo install sqlx-cli --version 0.9.1 --locked --no-default-features --features postgres,rustls
   ```

3. Start PostgreSQL. With Docker, `docker compose up -d` starts a development database on port 5433. You can also use your own server.
4. Point `DATABASE_URL` at the database, then apply the migrations:

   ```sh
   export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally
   cargo sqlx database create
   cargo sqlx migrate run
   ```

Tests that use `#[sqlx::test]` create and drop their own databases. The database user must be able to create databases.

To run the bot locally, see [README.md](README.md#run-rally). Use a test Discord application, or stop the deployed bot while you run a local instance with the same token.

## Checks

All of these must pass before you commit:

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
