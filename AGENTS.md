# Rally

Rally is a Discord bot that helps a friend group plan events. One instance serves many servers.

- A member creates an event with `/event`. Rally posts an embed with RSVP buttons: Going, Maybe, and Not going.
- Rally opens a thread for each event. Members who RSVP join the thread.
- Rally sends reminders and closes ended events on a schedule.
- Admins choose the events channel, timezone, and default reminder with `/settings`.
- A public homepage at `/` links to the Discord invite. `/health` serves health checks.

Goal: a small, reliable bot that is simple to run and maintain.

Stack: Rust 2024; poise and Serenity; PostgreSQL and SQLx; Tokio; axum; rustls.
The repository is hosted on GitHub. See `docs/PLAN.md` for the full design.

## Layout

- `src/main.rs`: Startup, shared state, and Discord event wiring.
- `src/config.rs`: Environment variables.
- `src/commands/`: Slash commands.
- `src/interactions/`: Button handlers and routing by custom ID.
- `src/db/`: Domain types, SQLx queries, and scheduler claims.
- `src/render.rs`: Embed and button builders.
- `src/timeparse.rs`: Date and duration parsers.
- `src/scheduler.rs`: Reminders and event jobs.
- `src/health.rs`: Web server and `/health`.
- `src/homepage.rs` and `src/homepage.html`: Homepage and invite link.
- `migrations/` and `.sqlx/`: Schema and offline query metadata.

## Conventions

- Use `anyhow` in handlers. Use `thiserror` in `db/` and `timeparse`.
- Do not use `unwrap()` outside tests.
- Use Serenity types for Discord IDs and `i64` in PostgreSQL. Convert in `db/`.
- Use compile-time checked SQLx queries. Commit the `.sqlx/` data.
- Route buttons by custom ID. Do not use button collectors.
- Use `--message-format short` for Cargo output.

## Local checks

Local Postgres uses trust authentication on port 5433. Docker is not installed.

```sh
export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally
```

If the server is down, start it:

```sh
pg_ctl -D ~/.local/share/postgres-rally -o "-p 5433 -k /tmp -c listen_addresses=127.0.0.1" -l ~/.local/share/postgres-rally/server.log start
```

Run `cargo sqlx migrate run`. Then make sure all of these pass before you commit:

```sh
cargo fmt --check
cargo clippy --all-targets --message-format short -- -D warnings
cargo test
cargo sqlx prepare --check
```
