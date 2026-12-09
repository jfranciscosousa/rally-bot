# Rally worker guide

Rust 2024; poise and Serenity; PostgreSQL and SQLx; Tokio; rustls. The repo
is local and has no Git remote. Commit on your slice branch. Do not push or
merge into `main`.

## Module map

- `src/main.rs`: Startup, shared state, and Discord event wiring.
- `src/config.rs`: Environment variables.
- `src/commands/`: The settings, event, and events slash commands.
- `src/interactions/`: Component IDs, router, RSVP, manage, and retry handlers.
- `src/db/`: Domain types, SQLx queries, and scheduler claims.
- `src/render.rs`: Pure embed and button builders.
- `src/timeparse.rs`: Pure date and duration parsers.
- `src/scheduler.rs`: Poll loop, jobs, and a Discord action trait for tests.
- `src/health.rs`: Health endpoint and healthcheck command.
- `migrations/` and `.sqlx/`: PostgreSQL schema and offline query metadata.

## Conventions

- Use `anyhow` in handlers and `thiserror` in `db/` and `timeparse`.
- Do not use `unwrap()` outside tests.
- Use Serenity types for Discord IDs and `i64` in PostgreSQL. Convert in `db/`.
- Use compile-time checked SQLx queries and commit their `.sqlx/` data.
- Route buttons by custom ID. Do not use button collectors.

## Local checks

Local Postgres uses trust authentication on port 5433. Docker is not installed.
Use the same server in all worktrees. Each `#[sqlx::test]` creates a separate
database.

```sh
export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally
```

If the server is down, start it:

```sh
pg_ctl -D ~/.local/share/postgres-rally -o "-p 5433 -k /tmp -c listen_addresses=127.0.0.1" -l ~/.local/share/postgres-rally/server.log start
```

Run the migrations with `cargo sqlx migrate run` before checking queries.
Each gate must pass before you hand back a slice:

```sh
cargo fmt --check
cargo clippy --all-targets --message-format short -- -D warnings
cargo test
cargo sqlx prepare --check
```

## Slice scope

- Read your slice brief and the files you own. Do not read the full repo.
- Find symbols with `ast-grep` or `rg`. Read files with offset and limit.
- Use `--message-format short` for Cargo output. Do not paste full build logs
  into reports.
- Edit only files owned by your slice. Request contract changes in your report.
