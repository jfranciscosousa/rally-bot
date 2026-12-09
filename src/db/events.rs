use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serenity::all::{ChannelId, GuildId, MessageId, UserId};
use sqlx::{PgPool, Postgres, Transaction};

use super::Result;

pub type EventId = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "event_status", rename_all = "snake_case")]
pub enum EventStatus {
    Scheduled,
    Ended,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub id: EventId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: Option<MessageId>,
    pub thread_id: Option<ChannelId>,
    pub creator_id: UserId,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub duration_minutes: Option<i32>,
    pub tz: Tz,
    pub reminder_minutes: Option<i32>,
    pub status: EventStatus,
    pub reminded_at: Option<DateTime<Utc>>,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct EventDetails {
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub duration_minutes: Option<i32>,
}

#[derive(Clone, Debug)]
pub struct NewEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub creator_id: UserId,
    pub details: EventDetails,
    pub tz: Tz,
    pub reminder_minutes: Option<i32>,
}

#[derive(Clone, Debug)]
pub struct UpcomingEvent {
    pub event: Event,
    pub going_count: i64,
}

#[derive(Clone, Debug)]
pub struct DueReminder {
    pub event: Event,
    pub skip_late: bool,
}

/// Insert a scheduled event with no Discord message or thread.
pub async fn insert(pool: &PgPool, event: &NewEvent) -> Result<Event> {
    todo!()
}

/// Read one event by ID within its guild.
pub async fn get(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<Option<Event>> {
    todo!()
}

/// Delete the event if posting its Discord message failed.
pub async fn delete(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<()> {
    todo!()
}

/// Record the new message and optional thread after the initial Discord post.
pub async fn set_discord_ids(
    pool: &PgPool,
    event_id: EventId,
    message_id: MessageId,
    thread_id: Option<ChannelId>,
) -> Result<()> {
    todo!()
}

/// Update the editable fields. Clear reminded_at only if starts_at changes.
/// Return None if the row is missing or cancelled.
pub async fn edit(
    pool: &PgPool,
    guild_id: GuildId,
    event_id: EventId,
    details: &EventDetails,
) -> Result<Option<Event>> {
    todo!()
}

/// Set the status to cancelled. Return None if missing or already cancelled.
pub async fn cancel(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<Option<Event>> {
    todo!()
}

/// List posted, upcoming scheduled events in start order, with Going counts.
pub async fn list_upcoming(
    pool: &PgPool,
    guild_id: GuildId,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<UpcomingEvent>> {
    todo!()
}

/// Claim due reminders with FOR UPDATE SKIP LOCKED and set reminded_at in the
/// same transaction. Mark reminders more than an hour late with skip_late.
pub async fn claim_due_reminders(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<DueReminder>> {
    todo!()
}

/// Claim scheduled events past start plus duration with FOR UPDATE SKIP LOCKED
/// and set them to ended in the same transaction. Missing duration means zero.
pub async fn claim_due_endings(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<Event>> {
    todo!()
}

/// Claim unarchived, non-cancelled events at least 24 hours past their start
/// with FOR UPDATE SKIP LOCKED and set archived_at in the same transaction.
pub async fn claim_due_archives(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<Event>> {
    todo!()
}

/// Lock posted events with no thread using FOR UPDATE SKIP LOCKED. The caller
/// keeps the transaction open until it records successful thread creation.
pub async fn claim_missing_threads(
    tx: &mut Transaction<'_, Postgres>,
    limit: i64,
) -> Result<Vec<Event>> {
    todo!()
}

/// Record the new thread ID in the transaction that claimed the event.
pub async fn set_thread_id(
    tx: &mut Transaction<'_, Postgres>,
    event_id: EventId,
    thread_id: ChannelId,
) -> Result<()> {
    todo!()
}
