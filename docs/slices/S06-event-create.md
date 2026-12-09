# S06: /event create

## Goal
Implement `/event`, the create flow, and the Try again retry in `src/commands/event.rs` and `src/interactions/retry.rs`.

## Spec
`/event [timezone] [reminder]`:
- Read `db::settings::get_or_create`. If no events channel: ephemeral "An admin must run `/settings` first."
- `timezone` default: guild setting. Invalid: ephemeral "Unknown timezone: X". `reminder` default: guild setting (`ReminderChoice::minutes`).
- Open the modal (`EventModal`: Title, When, Duration, Location, Description).
Modal pattern (poise 0.7.1): respond with `EventModal::create(defaults, custom_id)` (from `poise::Modal`), then await the submission with a `serenity::collector::ModalInteractionCollector` filtered by that custom ID and the user, timeout 15 minutes, and parse with `EventModal::parse(modal.data.clone())`. Use a unique custom ID per opening, for example `event-form:{interaction_id}`. The global router ignores modal interactions, so there is no conflict. Collectors are allowed for modals only, never for buttons.

`parse_event_details(input, tz, now)`: trim fields; blank optional fields become None; `starts_at = timeparse::parse_when`, `duration_minutes = timeparse::parse_duration`. The modal requires Title, so use the trimmed value as is. Do not panic on a blank title.

`submit_create(ctx, data, modal_interaction, options, input)`:
1. Parse. On error: `data.retry_cache.remember(user, interaction.id, options, input)`, then reply ephemeral with the error message and a **Try again** button, custom ID `ComponentId::Retry(interaction.id).to_string()`.
2. Defer the modal response (ephemeral). Insert the event (`db::events::insert`). Upsert the creator as Going (`db::rsvps::upsert`) so the first post shows them.
3. Post the embed and buttons (`render::event_embed`, `render::event_buttons`) in the events channel. If this fails: `db::events::delete`, log, and tell the user the post failed.
4. Create a public thread from the message: name = title (max 100 chars), auto-archive 7 days. If this fails: log, keep the event; the scheduler retries.
5. `db::events::set_discord_ids(message_id, thread_id)`. If the thread exists, add the creator to it (log failure).
6. Edit the deferred reply: "Event created: <message link>".

`retry.rs`:
- `RetryCache::remember`: store `RetryDraft` keyed by user, expires after `RETRY_TTL` (15 min); replace any older draft; prune expired entries. A poisoned mutex returns an error, not a panic.
- `RetryCache::take`: remove and return the draft only if the user matches, `source_id` matches, and it has not expired.
- `handle`: take the draft. Missing or expired: ephemeral "This form expired. Run /event again." Otherwise open the modal prefilled with the draft input (same modal pattern, on the component interaction), then call `submit_create` with the draft options.

## You own
- `src/commands/event.rs`, `src/interactions/retry.rs`. Remove their `#![allow(...)]` lines. You may remove the `#[allow(dead_code)]` on `ReminderChoice::minutes` in `src/commands/mod.rs` if it becomes used (report it).

## Contracts you use (do not change)
```rust
// main.rs
pub type Error = anyhow::Error;
pub type CommandContext<'a> = poise::ApplicationContext<'a, Data, Error>;
pub struct Data { pub pool: PgPool, pub config: Config, pub retry_cache: RetryCache, pub gateway_connected: Arc<AtomicBool> }
// config.rs: pub struct Config { pub discord_token: String, pub database_url: String, pub guild_id: GuildId, pub health_port: u16, pub rust_log: String }
// commands/mod.rs
pub enum ReminderChoice { Minutes15 = 15, Minutes30 = 30, Hour1 = 60, Hours2 = 120, Day1 = 1440, None = 0 } // poise::ChoiceParameter
impl ReminderChoice { pub fn minutes(self) -> Option<i32>; } // None choice -> None
```
```rust
// db/mod.rs: pub enum DbError {..}; pub type Result<T> = std::result::Result<T, DbError>;
// db/events.rs
pub type EventId = i64;
pub enum EventStatus { Scheduled, Ended, Cancelled }
pub struct Event { pub id: EventId, pub guild_id: GuildId, pub channel_id: ChannelId, pub message_id: Option<MessageId>,
  pub thread_id: Option<ChannelId>, pub creator_id: UserId, pub title: String, pub description: Option<String>,
  pub location: Option<String>, pub starts_at: DateTime<Utc>, pub duration_minutes: Option<i32>, pub tz: Tz,
  pub reminder_minutes: Option<i32>, pub status: EventStatus, pub reminded_at: Option<DateTime<Utc>>,
  pub archived_at: Option<DateTime<Utc>>, pub created_at: DateTime<Utc>, pub updated_at: DateTime<Utc> }
pub struct EventDetails { pub title: String, pub description: Option<String>, pub location: Option<String>, pub starts_at: DateTime<Utc>, pub duration_minutes: Option<i32> }
pub struct NewEvent { pub guild_id: GuildId, pub channel_id: ChannelId, pub creator_id: UserId, pub details: EventDetails, pub tz: Tz, pub reminder_minutes: Option<i32> }
pub struct UpcomingEvent { pub event: Event, pub going_count: i64 }
pub struct DueReminder { pub event: Event, pub skip_late: bool }
pub async fn insert(pool: &PgPool, event: &NewEvent) -> Result<Event>;
pub async fn get(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<Option<Event>>;
pub async fn delete(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<()>;
pub async fn set_discord_ids(pool: &PgPool, event_id: EventId, message_id: MessageId, thread_id: Option<ChannelId>) -> Result<()>;
pub async fn edit(pool: &PgPool, guild_id: GuildId, event_id: EventId, details: &EventDetails) -> Result<Option<Event>>; // clears reminded_at only if starts_at changes; None if missing or cancelled
pub async fn cancel(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<Option<Event>>; // None if missing or already cancelled
pub async fn list_upcoming(pool: &PgPool, guild_id: GuildId, now: DateTime<Utc>, limit: i64) -> Result<Vec<UpcomingEvent>>;
// db/rsvps.rs
pub enum RsvpStatus { Going, Maybe, No }
pub struct Rsvp { pub event_id: EventId, pub user_id: UserId, pub status: RsvpStatus, pub updated_at: DateTime<Utc> }
pub async fn upsert(pool: &PgPool, event_id: EventId, user_id: UserId, status: RsvpStatus) -> Result<Option<Rsvp>>; // None if event missing or not scheduled
pub async fn list(pool: &PgPool, event_id: EventId) -> Result<Vec<Rsvp>>;
// render.rs
pub fn event_embed(event: &Event, rsvps: &[Rsvp]) -> CreateEmbed;
pub fn event_buttons(event_id: EventId, status: EventStatus) -> Vec<CreateActionRow>; // Ended: RSVP disabled; Cancelled: all disabled
```
```rust
// commands/event.rs (implement; keep signatures)
#[derive(Clone, Debug, poise::Modal)] pub struct EventModal { pub title: String, pub when: String, pub duration: Option<String>, pub location: Option<String>, pub description: Option<String> }
#[derive(Clone, Copy, Debug)] pub struct CreateOptions { pub guild_id: GuildId, pub channel_id: ChannelId, pub timezone: Tz, pub reminder_minutes: Option<i32> }
pub async fn event(ctx: CommandContext<'_>, timezone: Option<String>, reminder: Option<ReminderChoice>) -> Result<(), Error>;
pub async fn submit_create(ctx: &Context, data: &Data, interaction: &ModalInteraction, options: CreateOptions, input: EventModal) -> Result<(), Error>;
pub fn parse_event_details(input: &EventModal, timezone: Tz, now: DateTime<Utc>) -> Result<EventDetails, crate::timeparse::TimeParseError>;
// interactions/retry.rs (implement; keep signatures)
pub const RETRY_TTL: Duration; pub struct RetryDraft { pub source_id: InteractionId, pub options: CreateOptions, pub input: EventModal, pub expires_at: Instant }
impl RetryCache { pub fn remember(&self, user: UserId, source_id: InteractionId, options: CreateOptions, input: EventModal) -> Result<(), Error>;
  pub fn take(&self, user: UserId, source_id: InteractionId) -> Result<Option<RetryDraft>, Error>; }
pub async fn handle(ctx: &Context, data: &Data, interaction: &ComponentInteraction, source_id: InteractionId) -> Result<(), Error>;
// timeparse.rs
pub fn parse_when(input: &str, tz: Tz, now: DateTime<Utc>) -> Result<DateTime<Utc>, TimeParseError>;
pub fn parse_duration(input: Option<&str>) -> Result<Option<i32>, TimeParseError>; // TimeParseError: Display gives the user message
// commands/settings.rs
pub async fn autocomplete_timezone(ctx: poise::Context<'_, Data, Error>, partial: &str) -> CreateAutocompleteResponse;
// interactions/mod.rs
pub enum ComponentId { .., Retry(InteractionId) } // Display -> "retry:{id}"
```

## Out of scope
- RSVP buttons (S8), Manage/Edit/Cancel (S9), scheduler thread retry (S7).

## Acceptance
- Unit tests: `parse_event_details` (valid input, blank optional fields to None, invalid when, past date, bad duration); `RetryCache` (take by owner with correct token, wrong user, wrong token, expired, replace older draft, take twice returns None).
- All gates from `AGENTS.md` pass.

## Environment
- Local Postgres (trust auth): `export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally`. Run `cargo sqlx migrate run` once. If it is down, use the start command in `AGENTS.md`.
- Docker is not installed. There is no Git remote. Commit on your branch. Do not push or merge.
- No Discord token is available. Do not try to run the bot against Discord. Test pure logic with unit tests.
- Read `AGENTS.md` first. Do not read `docs/PLAN.md` or files outside your slice except to look up a contract.

## Report (10 lines maximum)
Branch <name>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
