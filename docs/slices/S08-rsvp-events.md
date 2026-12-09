# S08: RSVP and /events

## Goal
Implement RSVP button handling in `src/interactions/rsvp.rs` and the `/events` list in `src/commands/events.rs`.

## Spec
RSVP (`rsvp:{event_id}:{going|maybe|no}`, already routed):
- Guild ID comes from `interaction.guild_id`.
- `db::rsvps::upsert`. If None (missing or not scheduled): ephemeral reply "This event is closed for RSVPs." and stop.
- Load the event (`db::events::get`) and `db::rsvps::list`. Respond with `CreateInteractionResponse::UpdateMessage` containing `render::event_embed` and `render::event_buttons`. No separate edit request.
- After responding: for Going or Maybe, if `thread_id` is set, add the user to the thread (`add_thread_member`); log failures, do not reply. Not going: do not remove the user.

`/events` (ephemeral):
- `db::events::list_upcoming(guild, Utc::now(), 10)`.
- One line per event: `**{title}** <t:UNIX:R> · ✅ {going_count} · [Open](https://discord.com/channels/{guild}/{channel}/{message})`. Truncate titles to 80 chars. Empty: "No upcoming events." Keep the reply under 2000 chars.

## You own
- `src/interactions/rsvp.rs`, `src/commands/events.rs`. Remove their `#![allow(...)]` lines.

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
// interactions/rsvp.rs (implement; keep signature)
pub async fn handle(ctx: &Context, data: &Data, interaction: &ComponentInteraction, event_id: EventId, status: RsvpStatus) -> Result<(), Error>;
// commands/events.rs (implement; keep signature and attributes)
#[poise::command(slash_command, guild_only, ephemeral)] pub async fn events(ctx: CommandContext<'_>) -> Result<(), Error>;
```

## Out of scope
- Manage, Edit, Cancel (S9).

## Acceptance
- Unit tests for pure helpers: the `/events` line format, title truncation, empty list text, 2000-char limit. Extract them as private functions.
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
