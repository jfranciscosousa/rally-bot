# S01: Time parsing

## Goal
Implement `parse_when` and `parse_duration` in `src/timeparse.rs` as pure, unit-tested functions.

## Spec
- The **When** field accepts natural-language English (`friday 8pm`, `tomorrow 21:00`, `in 2 hours`) and absolute input (`2026-12-20 21:00`). Use the `interim` crate (feature `chrono_0_4` is enabled): `interim::parse_date_string(input, now_in_tz, interim::Dialect::Uk)`.
- Interpret the input in the given IANA timezone `tz`. Return UTC.
- Reject a parse failure with `InvalidWhen`. Reject a result at or before `now` with `NotFuture`.
- DST: for a wall-clock time that does not exist in `tz` (spring forward gap) return `NonexistentLocalTime`. For an ambiguous wall-clock time (fall back overlap) return `AmbiguousLocalTime`. If `interim` resolves these silently, parse to a naive local time first and localize with `tz.from_local_datetime(..)` (`LocalResult`). Example: Europe/Lisbon 2026-03-29 01:30 does not exist; 2026-10-25 01:30 is ambiguous.
- Trim input. Blank **When** is `InvalidWhen`.
- **Duration** uses `humantime` (`2h`, `90m`, `1h 30m`). `None` or blank input returns `Ok(None)`. The result is whole minutes. Zero, sub-minute remainders, or invalid input return `InvalidDuration`. More than 7 days (10080 minutes) returns `DurationOutOfRange`.

## You own
- `src/timeparse.rs` only. Remove the `#![allow(...)]` line when done.

## Contracts you use (do not change)
```rust
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TimeParseError { InvalidWhen, NonexistentLocalTime, AmbiguousLocalTime, NotFuture, InvalidDuration, DurationOutOfRange }
pub fn parse_when(input: &str, tz: Tz, now: DateTime<Utc>) -> Result<DateTime<Utc>, TimeParseError>;
pub fn parse_duration(input: Option<&str>) -> Result<Option<i32>, TimeParseError>;
```
Keep the existing error messages. Private helpers are allowed.

## Out of scope
- Modal handling and event creation (S6).

## Acceptance
- Unit tests with a fixed `now`: relative input (`friday 8pm`, `tomorrow 9am`), absolute input, two different timezones give different UTC results, DST gap and overlap days, past and equal-to-now rejected, durations (`2h`, `90m`, `1h 30m`, blank, `None`, `0m`, `30s`, `8d`, garbage).
- No `unwrap()` outside tests. All gates from `AGENTS.md` pass.

## Environment
- Local Postgres (trust auth): `export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally`. Run `cargo sqlx migrate run` once. If it is down, use the start command in `AGENTS.md`.
- Docker is not installed. There is no Git remote. Commit on your branch. Do not push or merge.
- Read `AGENTS.md` first. Do not read `docs/PLAN.md` or files outside your slice except to look up a contract.

## Report (10 lines maximum)
Branch <name>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
