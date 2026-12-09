# S03: DB layer

## Goal
Implement all queries in `src/db/**` with compile-time checked SQLx macros, commit `.sqlx/`, and add `#[sqlx::test]` tests.

## Spec
Schema: `migrations/0001_init.sql` (do not change it). Discord IDs are `BIGINT` in Postgres and serenity ID types in Rust. Implement `encode_snowflake`/`decode_snowflake` (reject values that do not fit or are not positive) and use them for every ID. Parse `tz` TEXT with `Tz::from_str`; unknown values return `DbError::InvalidStoredTimezone`.

Query rules:
- `settings::get_or_create`: `INSERT ... ON CONFLICT DO NOTHING` then select (or one CTE). `upsert`: only supplied fields change; `Some(None)` for the reminder sets NULL; set `updated_at = now()`.
- `events::insert`: status scheduled, no message or thread. `get` and `delete` filter by guild.
- `set_discord_ids`: set message_id and thread_id, `updated_at = now()`.
- `edit`: update title, description, location, starts_at, duration_minutes, `updated_at`. Clear `reminded_at` only if `starts_at` changes. Return None if missing or cancelled.
- `cancel`: set cancelled. Return None if missing or already cancelled.
- `list_upcoming`: status scheduled, message_id not null, `starts_at + coalesce(duration,0) minutes > now`, order by starts_at, with the count of Going RSVPs, `LIMIT`.
- `rsvps::upsert`: insert from `events` where id matches and status = scheduled, `ON CONFLICT (event_id,user_id) DO UPDATE` status and updated_at. Return None if no row (missing or not scheduled). `rsvps::list`: order by updated_at, user_id.

Scheduler claims (each one statement or transaction; rows locked with `FOR UPDATE SKIP LOCKED`; marker set in the same transaction; return the claimed rows; `LIMIT` applies):
| Function | Condition | Marker |
|---|---|---|
| `claim_due_reminders` | status scheduled, reminder_minutes not null, reminded_at null, thread_id not null, `starts_at - reminder <= now` | `reminded_at = now`. `skip_late = now - (starts_at - reminder) > 1 hour` |
| `claim_due_endings` | status scheduled, `starts_at + coalesce(duration,0) <= now` | status ended |
| `claim_due_archives` | archived_at null, status <> cancelled, thread_id not null, `starts_at + 24h <= now` | `archived_at = now` |
| `claim_missing_threads` (in caller's tx) | thread_id null, message_id not null, status scheduled | none (caller calls `set_thread_id`) |
Use the `now` argument, not SQL `now()`, in claim conditions so tests are deterministic. A suggested shape: `UPDATE events SET ... WHERE id IN (SELECT id FROM events WHERE ... ORDER BY starts_at LIMIT $n FOR UPDATE SKIP LOCKED) RETURNING ...`.

## You own
- `src/db/**` and `.sqlx/`. Remove the `#![allow(...)]` line in `db/mod.rs` when done. Private row structs and helpers are allowed.

## Contracts you use (do not change)
All public types and function signatures that already exist in `src/db/mod.rs`, `events.rs`, `rsvps.rs`, and `settings.rs`. Read them; they are the contract. Doc comments state the behavior.

## Out of scope
- Discord calls and the poll loop (S7).

## Acceptance
- `#[sqlx::test]` tests: settings get_or_create defaults and patch (including clearing the reminder); insert/get round trip of every field; RSVP upsert insert then update, and None for a cancelled event; edit clears reminded_at only on time change; each claim returns a row once and not on a second call (idempotency); skip_late true when more than 1 hour late and false otherwise; endings respect duration; archives skip cancelled; list_upcoming Going count.
- `.sqlx/` updated: `cargo sqlx prepare` then `cargo sqlx prepare --check` passes.
- All gates from `AGENTS.md` pass.

## Environment
- Local Postgres (trust auth): `export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally`. Run `cargo sqlx migrate run` once. If it is down, use the start command in `AGENTS.md`.
- Docker is not installed. There is no Git remote. Commit on your branch. Do not push or merge.
- Read `AGENTS.md` first. Do not read `docs/PLAN.md` or files outside your slice except to look up a contract.

## Report (10 lines maximum)
Branch <name>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
