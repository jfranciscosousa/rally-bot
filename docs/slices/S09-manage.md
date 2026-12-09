# S09: Manage (edit and cancel)

## Goal
Implement `src/interactions/manage.rs`: the permission check, the Manage menu, Edit, and Cancel.

## Spec
- `can_manage(creator, actor, permissions)`: true if `actor == creator` or `permissions` contains `ADMINISTRATOR`. Permissions come from `interaction.member.as_ref().and_then(|m| m.permissions)` (no cache).
- Load the event with `db::events::get(pool, interaction.guild_id, id)`. Missing: ephemeral "This event no longer exists."
- Unauthorized (all three handlers): ephemeral "Only the creator or an admin can manage this event."
- **Manage** (`manage:{id}`): ephemeral reply with two buttons: **Edit** (`ComponentId::Edit(id)`, primary) and **Cancel event** (`ComponentId::Cancel(id)`, danger). If the event is cancelled: ephemeral "This event is cancelled." with no buttons.
- **Edit** (`edit:{id}`): only for scheduled events (otherwise ephemeral "Only scheduled events can be edited."). Open `EventModal` prefilled: title; when = `starts_at` in `event.tz` formatted `%Y-%m-%d %H:%M`; duration as `1h 30m`/`45m`/`3h` or empty; location; description.
  Modal pattern (poise 0.7.1): respond with `EventModal::create(defaults, custom_id)` (from `poise::Modal`), then await the submission with a `serenity::collector::ModalInteractionCollector` filtered by that custom ID and the user, timeout 15 minutes, and parse with `EventModal::parse(modal.data.clone())`. Use a unique custom ID per opening, for example `event-form:{interaction_id}`. The global router ignores modal interactions, so there is no conflict. Collectors are allowed for modals only, never for buttons.
  On submit: `commands::event::parse_event_details(&input, event.tz, Utc::now())`. Parse error: ephemeral reply with the error message (no retry cache; the user can click Edit again). Otherwise `db::events::edit` (None: ephemeral "This event can no longer be edited."). Update the event message (`channel_id.edit_message` with `render::event_embed` + `render::event_buttons`). If `starts_at` changed and the thread exists: post `🕐 Time changed: <t:UNIX:F>` in the thread (the thread may be archived; sending a message unarchives it unless locked). Reply ephemeral "Event updated."
- **Cancel** (`cancel:{id}`): `db::events::cancel` (None: ephemeral "This event is already cancelled."). Respond to the button with `UpdateMessage` "Event cancelled." and no components. Then edit the event message (embed + buttons for Cancelled), post "❌ This event was cancelled." in the thread, then archive and lock the thread (`EditThread::new().archived(true).locked(true)`). Log Discord failures after the DB change; do not undo it.

## You own
- `src/interactions/manage.rs` only. Remove the `#![allow(...)]` line.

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
// interactions/manage.rs (implement; keep signatures)
pub fn can_manage(creator: UserId, actor: UserId, permissions: Option<Permissions>) -> bool;
pub async fn handle_manage(ctx: &Context, data: &Data, interaction: &ComponentInteraction, event_id: EventId) -> Result<(), Error>;
pub async fn handle_edit(ctx: &Context, data: &Data, interaction: &ComponentInteraction, event_id: EventId) -> Result<(), Error>;
pub async fn handle_cancel(ctx: &Context, data: &Data, interaction: &ComponentInteraction, event_id: EventId) -> Result<(), Error>;
// commands/event.rs (merged in S6)
#[derive(Clone, Debug, poise::Modal)] pub struct EventModal { pub title: String, pub when: String, pub duration: Option<String>, pub location: Option<String>, pub description: Option<String> }
pub fn parse_event_details(input: &EventModal, timezone: Tz, now: DateTime<Utc>) -> Result<EventDetails, crate::timeparse::TimeParseError>;
// interactions/mod.rs
pub enum ComponentId { Rsvp(EventId, RsvpStatus), Manage(EventId), Edit(EventId), Cancel(EventId), Retry(InteractionId) } // Display gives the custom ID
```

## Out of scope
- RSVP (S8). Scheduler reminders (S7 handles reset `reminded_at` via `db::events::edit`).

## Acceptance
- Unit tests: `can_manage` (creator, admin, other user, None permissions); modal prefill (time in the event timezone, duration format, round trip through `parse_event_details` for a future time). Extract prefill as a private pure function.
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
