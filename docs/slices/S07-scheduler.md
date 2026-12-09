# S07: Scheduler

## Goal
Implement the poll loop, the four jobs, and the serenity `Http` implementation of `DiscordActions` in `src/scheduler.rs`.

## Spec
- `run`: one Tokio task. `tokio::time::interval(POLL_INTERVAL)` with `MissedTickBehavior::Skip`. Each tick calls `run_once(&pool, &*discord, Utc::now())`. Log errors with `tracing`; never stop the loop.
- `run_once` order: thread retry, reminders, endings, archives. One job failing must not skip the other jobs: log it and continue. Return the first error after all jobs ran (or Ok). A Discord failure for one event must not stop the job for other events. Batch limit: 25 per claim.
- **Thread retry:** begin a transaction; `claim_missing_threads(&mut tx, 25)`; for each event: `create_thread(channel_id, message_id, title)`; on success `set_thread_id`, then `add_thread_member` for the creator and all Going and Maybe users (`rsvps::list`; log failures). Commit at the end.
- **Reminder:** `claim_due_reminders`. If `skip_late`: do nothing (already marked). Otherwise post in the thread: `⏰ **{title}** starts <t:UNIX:R>` and the mentions of Going and Maybe users. Set allowed mentions to exactly those users (no everyone, no roles).
- **Ended:** `claim_due_endings`. If `message_id` is set: edit the event message with `render::event_embed(event, rsvps)` and `render::event_buttons(id, Ended)`.
- **Archive:** `claim_due_archives`. `archive_thread(thread_id)`.
- `impl DiscordActions for Http`: `post_in_thread` = `thread_id.send_message`; `edit_event_message` = `channel_id.edit_message`; `archive_thread` = `thread_id.edit_thread(EditThread::new().archived(true))`; `create_thread` = `channel_id.create_thread_from_message(message_id, CreateThread::new(title≤100 chars).kind(PublicThread).auto_archive_duration(OneWeek))`; `add_thread_member` = `thread_id.add_thread_member`.

## You own
- `src/scheduler.rs` only. Remove the `#![allow(...)]` line.

## Contracts you use (do not change)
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
// db/events.rs (scheduler claims; each claim marks rows in the same transaction)
pub async fn claim_due_reminders(pool: &PgPool, now: DateTime<Utc>, limit: i64) -> Result<Vec<DueReminder>>;
pub async fn claim_due_endings(pool: &PgPool, now: DateTime<Utc>, limit: i64) -> Result<Vec<Event>>;   // sets status ended
pub async fn claim_due_archives(pool: &PgPool, now: DateTime<Utc>, limit: i64) -> Result<Vec<Event>>;  // sets archived_at
pub async fn claim_missing_threads(tx: &mut Transaction<'_, Postgres>, limit: i64) -> Result<Vec<Event>>;
pub async fn set_thread_id(tx: &mut Transaction<'_, Postgres>, event_id: EventId, thread_id: ChannelId) -> Result<()>;
// scheduler.rs (implement; keep signatures)
pub const POLL_INTERVAL: Duration;
#[serenity::async_trait] pub trait DiscordActions: Send + Sync {
  async fn post_in_thread(&self, thread_id: ChannelId, message: CreateMessage) -> Result<(), Error>;
  async fn edit_event_message(&self, channel_id: ChannelId, message_id: MessageId, message: EditMessage) -> Result<(), Error>;
  async fn archive_thread(&self, thread_id: ChannelId) -> Result<(), Error>;
  async fn create_thread(&self, channel_id: ChannelId, message_id: MessageId, title: &str) -> Result<ChannelId, Error>;
  async fn add_thread_member(&self, thread_id: ChannelId, user_id: UserId) -> Result<(), Error>; }
pub async fn run<D: DiscordActions>(pool: PgPool, discord: Arc<D>);
pub async fn run_once(pool: &PgPool, discord: &impl DiscordActions, now: DateTime<Utc>) -> Result<(), Error>;
```
`main.rs` calls `scheduler::run(pool, Arc<Http>)`. If `run` needs `D: 'static` or similar bounds, you may add them; report it.

## Out of scope
- DB query bodies (S3, merged). Thread creation during /event (S6).

## Acceptance
- `#[sqlx::test]` tests with a fake `DiscordActions` that records calls (and can fail on demand): reminder posted once with the right mentions across two ticks; late reminder skipped and not posted; ended edits the message once; archive once and never for cancelled; thread retry creates the thread, stores the ID, adds the creator and Going/Maybe users; a failing `create_thread` for one event leaves `thread_id` NULL and does not block other jobs. Create rows with `db::events::insert`, `set_discord_ids`, `rsvps::upsert`.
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
