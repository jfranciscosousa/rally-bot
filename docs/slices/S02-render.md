# S02: Render

## Goal
Implement the pure embed and button builders in `src/render.rs`, with unit tests.

## Spec
Embed (`event_embed`):
- Title: the event title. Description: the event description, if any.
- Fields: **When**: `<t:UNIX:F>` + ` (<t:UNIX:R>)`. **Duration** (only if set): for example `3h`, `1h 30m`, `45m`. **Location** (only if set). **Created by**: `<@creator>`.
- Then three inline fields: `✅ Going (N)`, `❓ Maybe (N)`, `❌ Not going (N)`. Values: user mentions `<@id>` separated by newlines (no cache, so no names), up to 20 per status, then a line `+N more`. Empty list: `-`.
- Footer text by status: `Scheduled`, `Ended`, `Cancelled`. Use a different color per status (choose any).
- Respect Discord limits: title 256 chars, description 4096, field value 1024. Truncate with `…`.
- Keep the RSVP order from the input slice.

Buttons (`event_buttons`): one row: `✅ Going` (success), `❓ Maybe` (primary), `❌ Not going` (secondary), `⚙️ Manage` (secondary). Custom IDs come from `crate::interactions::ComponentId` via `to_string()`: `rsvp:{id}:going|maybe|no`, `manage:{id}`.
- `Scheduled`: all enabled. `Ended`: RSVP buttons disabled, Manage enabled. `Cancelled`: all disabled.

## You own
- `src/render.rs` only. Remove the `#![allow(...)]` line when done.

## Contracts you use (do not change)
```rust
// render.rs (implement these)
pub fn event_embed(event: &Event, rsvps: &[Rsvp]) -> CreateEmbed;
pub fn event_buttons(event_id: EventId, status: EventStatus) -> Vec<CreateActionRow>;
// db (read only)
pub type EventId = i64;
pub enum EventStatus { Scheduled, Ended, Cancelled }
pub enum RsvpStatus { Going, Maybe, No }
pub struct Rsvp { pub event_id: EventId, pub user_id: UserId, pub status: RsvpStatus, pub updated_at: DateTime<Utc> }
pub struct Event { pub id: EventId, pub guild_id: GuildId, pub channel_id: ChannelId, pub message_id: Option<MessageId>,
  pub thread_id: Option<ChannelId>, pub creator_id: UserId, pub title: String, pub description: Option<String>,
  pub location: Option<String>, pub starts_at: DateTime<Utc>, pub duration_minutes: Option<i32>, pub tz: Tz,
  pub reminder_minutes: Option<i32>, pub status: EventStatus, pub reminded_at: Option<DateTime<Utc>>,
  pub archived_at: Option<DateTime<Utc>>, pub created_at: DateTime<Utc>, pub updated_at: DateTime<Utc> }
// interactions/mod.rs
pub enum ComponentId { Rsvp(EventId, RsvpStatus), Manage(EventId), Edit(EventId), Cancel(EventId), Retry(InteractionId) } // impl Display
```
Tests can inspect builders with `serde_json::to_value` (serenity builders implement `Serialize`). If you need `serde_json` as a dev-dependency, you may add it to `Cargo.toml` `[dev-dependencies]` only, and report it.

## Out of scope
- Sending or editing messages (S6–S9).

## Acceptance
- Tests: 25 Going users show 20 mentions and `+5 more`; empty lists show `-`; footer per status; optional fields omitted when `None`; duration format; long title truncated; button disabled flags for all three states; custom IDs.
- All gates from `AGENTS.md` pass.

## Environment
- Local Postgres (trust auth): `export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally`. Run `cargo sqlx migrate run` once. If it is down, use the start command in `AGENTS.md`.
- Docker is not installed. There is no Git remote. Commit on your branch. Do not push or merge.
- Read `AGENTS.md` first. Do not read `docs/PLAN.md` or files outside your slice except to look up a contract.

## Report (10 lines maximum)
Branch <name>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
