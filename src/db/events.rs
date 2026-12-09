use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serenity::all::{ChannelId, GuildId, MessageId, UserId};
use sqlx::{PgPool, Postgres, Transaction};

use std::str::FromStr;

use super::{DbError, Result, decode_snowflake, encode_snowflake};

pub type EventId = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "event_status", rename_all = "snake_case")]
pub enum EventStatus {
    Scheduled,
    Ended,
    Cancelled,
}

#[derive(Clone, Debug)]
// Mirrors the full table row; some columns have no reader yet.
#[allow(dead_code)]
pub struct Event {
    pub id: EventId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: Option<MessageId>,
    pub thread_id: Option<ChannelId>,
    pub thread_controls_message_id: Option<MessageId>,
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

struct EventRow {
    id: i64,
    guild_id: i64,
    channel_id: i64,
    message_id: Option<i64>,
    thread_id: Option<i64>,
    thread_controls_message_id: Option<i64>,
    creator_id: i64,
    title: String,
    description: Option<String>,
    location: Option<String>,
    starts_at: DateTime<Utc>,
    duration_minutes: Option<i32>,
    tz: String,
    reminder_minutes: Option<i32>,
    status: EventStatus,
    reminded_at: Option<DateTime<Utc>>,
    archived_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<EventRow> for Event {
    type Error = DbError;

    fn try_from(row: EventRow) -> Result<Self> {
        Ok(Event {
            id: row.id,
            guild_id: GuildId::new(decode_snowflake(row.guild_id)?),
            channel_id: ChannelId::new(decode_snowflake(row.channel_id)?),
            message_id: row
                .message_id
                .map(|id| decode_snowflake(id).map(MessageId::new))
                .transpose()?,
            thread_id: row
                .thread_id
                .map(|id| decode_snowflake(id).map(ChannelId::new))
                .transpose()?,
            thread_controls_message_id: row
                .thread_controls_message_id
                .map(|id| decode_snowflake(id).map(MessageId::new))
                .transpose()?,
            creator_id: UserId::new(decode_snowflake(row.creator_id)?),
            title: row.title,
            description: row.description,
            location: row.location,
            starts_at: row.starts_at,
            duration_minutes: row.duration_minutes,
            tz: Tz::from_str(&row.tz).map_err(|_| DbError::InvalidStoredTimezone(row.tz))?,
            reminder_minutes: row.reminder_minutes,
            status: row.status,
            reminded_at: row.reminded_at,
            archived_at: row.archived_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

fn convert_all(rows: Vec<EventRow>) -> Result<Vec<Event>> {
    rows.into_iter().map(Event::try_from).collect()
}

/// Convert claimed rows, then commit. On failure, roll back explicitly so row
/// locks are released before this function returns.
async fn commit_converted(
    tx: Transaction<'_, Postgres>,
    rows: Vec<EventRow>,
) -> Result<Vec<Event>> {
    match convert_all(rows) {
        Ok(events) => {
            tx.commit().await?;
            Ok(events)
        }
        Err(err) => {
            tx.rollback().await?;
            Err(err)
        }
    }
}

/// Insert a scheduled event with no Discord message or thread.
pub async fn insert(pool: &PgPool, event: &NewEvent) -> Result<Event> {
    let guild_id = encode_snowflake(event.guild_id.get())?;
    let channel_id = encode_snowflake(event.channel_id.get())?;
    let creator_id = encode_snowflake(event.creator_id.get())?;
    let row = sqlx::query_as!(
        EventRow,
        r#"INSERT INTO events
             (guild_id, channel_id, creator_id, title, description, location,
              starts_at, duration_minutes, tz, reminder_minutes)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
           RETURNING id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at"#,
        guild_id,
        channel_id,
        creator_id,
        event.details.title,
        event.details.description,
        event.details.location,
        event.details.starts_at,
        event.details.duration_minutes,
        event.tz.name(),
        event.reminder_minutes,
    )
    .fetch_one(pool)
    .await?;
    row.try_into()
}

/// Read one event by ID within its guild.
pub async fn get(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<Option<Event>> {
    let guild_id = encode_snowflake(guild_id.get())?;
    let row = sqlx::query_as!(
        EventRow,
        r#"SELECT id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at
           FROM events WHERE id = $1 AND guild_id = $2"#,
        event_id,
        guild_id,
    )
    .fetch_optional(pool)
    .await?;
    row.map(Event::try_from).transpose()
}

/// Delete the event if posting its Discord message failed.
pub async fn delete(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<()> {
    let guild_id = encode_snowflake(guild_id.get())?;
    sqlx::query!(
        "DELETE FROM events WHERE id = $1 AND guild_id = $2",
        event_id,
        guild_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Record the new message and optional thread after the initial Discord post.
pub async fn set_discord_ids(
    pool: &PgPool,
    event_id: EventId,
    message_id: MessageId,
    thread_id: Option<ChannelId>,
) -> Result<()> {
    let message_id = encode_snowflake(message_id.get())?;
    let thread_id = thread_id.map(|id| encode_snowflake(id.get())).transpose()?;
    sqlx::query!(
        "UPDATE events SET message_id = $2, thread_id = $3, updated_at = now() WHERE id = $1",
        event_id,
        message_id,
        thread_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Update the editable fields. Clear reminded_at only if starts_at changes.
/// Return None if the row is missing or not scheduled.
pub async fn edit(
    pool: &PgPool,
    guild_id: GuildId,
    event_id: EventId,
    details: &EventDetails,
) -> Result<Option<Event>> {
    let guild_id = encode_snowflake(guild_id.get())?;
    let row = sqlx::query_as!(
        EventRow,
        r#"UPDATE events SET
             title = $3, description = $4, location = $5,
             reminded_at = CASE WHEN starts_at IS DISTINCT FROM $6 THEN NULL ELSE reminded_at END,
             starts_at = $6, duration_minutes = $7, updated_at = now()
           WHERE id = $1 AND guild_id = $2 AND status = 'scheduled'
           RETURNING id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at"#,
        event_id,
        guild_id,
        details.title,
        details.description,
        details.location,
        details.starts_at,
        details.duration_minutes,
    )
    .fetch_optional(pool)
    .await?;
    row.map(Event::try_from).transpose()
}

/// Set the status to cancelled. Return None if missing or already cancelled.
pub async fn cancel(pool: &PgPool, guild_id: GuildId, event_id: EventId) -> Result<Option<Event>> {
    let guild_id = encode_snowflake(guild_id.get())?;
    let row = sqlx::query_as!(
        EventRow,
        r#"UPDATE events SET status = 'cancelled', updated_at = now()
           WHERE id = $1 AND guild_id = $2 AND status <> 'cancelled'
           RETURNING id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at"#,
        event_id,
        guild_id,
    )
    .fetch_optional(pool)
    .await?;
    row.map(Event::try_from).transpose()
}

/// List posted, upcoming scheduled events in start order, with Going counts.
pub async fn list_upcoming(
    pool: &PgPool,
    guild_id: GuildId,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<UpcomingEvent>> {
    let guild_id = encode_snowflake(guild_id.get())?;
    let rows = sqlx::query_as!(
        EventRow,
        r#"SELECT id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at
           FROM events
           WHERE guild_id = $1 AND status = 'scheduled' AND message_id IS NOT NULL
             AND starts_at + coalesce(duration_minutes, 0) * interval '1 minute' > $2
           ORDER BY starts_at, id
           LIMIT $3"#,
        guild_id,
        now,
        limit,
    )
    .fetch_all(pool)
    .await?;
    let events = convert_all(rows)?;
    let ids: Vec<i64> = events.iter().map(|event| event.id).collect();
    let counts = sqlx::query!(
        r#"SELECT event_id, count(*) AS "going_count!"
           FROM rsvps WHERE event_id = ANY($1) AND status = 'going'
           GROUP BY event_id"#,
        &ids,
    )
    .fetch_all(pool)
    .await?;
    Ok(events
        .into_iter()
        .map(|event| {
            let going_count = counts
                .iter()
                .find(|count| count.event_id == event.id)
                .map_or(0, |count| count.going_count);
            UpcomingEvent { event, going_count }
        })
        .collect())
}

/// Claim due reminders with FOR UPDATE SKIP LOCKED and set reminded_at in the
/// same transaction. Mark reminders more than an hour late with skip_late.
pub async fn claim_due_reminders(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<DueReminder>> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query_as!(
        EventRow,
        r#"UPDATE events SET reminded_at = $1
           WHERE id IN (
             SELECT id FROM events
             WHERE status = 'scheduled' AND reminder_minutes IS NOT NULL
               AND reminded_at IS NULL AND thread_id IS NOT NULL
               AND starts_at - reminder_minutes * interval '1 minute' <= $1
             ORDER BY starts_at, id
             LIMIT $2
             FOR UPDATE SKIP LOCKED)
           RETURNING id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at"#,
        now,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;
    let events = commit_converted(tx, rows).await?;
    let mut due = Vec::with_capacity(events.len());
    for event in events {
        let minutes = i64::from(event.reminder_minutes.unwrap_or(0));
        let reminder_at = event.starts_at - chrono::Duration::minutes(minutes);
        let skip_late = now - reminder_at > chrono::Duration::hours(1);
        due.push(DueReminder { event, skip_late });
    }
    due.sort_by_key(|reminder| (reminder.event.starts_at, reminder.event.id));
    Ok(due)
}

/// Claim scheduled events past start plus duration with FOR UPDATE SKIP LOCKED
/// and set them to ended in the same transaction. Missing duration means zero.
pub async fn claim_due_endings(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<Event>> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query_as!(
        EventRow,
        r#"UPDATE events SET status = 'ended', updated_at = $1
           WHERE id IN (
             SELECT id FROM events
             WHERE status = 'scheduled'
               AND starts_at + coalesce(duration_minutes, 0) * interval '1 minute' <= $1
             ORDER BY starts_at, id
             LIMIT $2
             FOR UPDATE SKIP LOCKED)
           RETURNING id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at"#,
        now,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut events = commit_converted(tx, rows).await?;
    events.sort_by_key(|event| (event.starts_at, event.id));
    Ok(events)
}

/// Claim unarchived, non-cancelled events at least 24 hours past their start
/// with FOR UPDATE SKIP LOCKED and set archived_at in the same transaction.
pub async fn claim_due_archives(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<Event>> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query_as!(
        EventRow,
        r#"UPDATE events SET archived_at = $1
           WHERE id IN (
             SELECT id FROM events
             WHERE archived_at IS NULL AND status <> 'cancelled'
               AND thread_id IS NOT NULL
               AND starts_at + interval '24 hours' <= $1
             ORDER BY starts_at, id
             LIMIT $2
             FOR UPDATE SKIP LOCKED)
           RETURNING id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at"#,
        now,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut events = commit_converted(tx, rows).await?;
    events.sort_by_key(|event| (event.starts_at, event.id));
    Ok(events)
}

pub async fn list_missing_threads(pool: &PgPool, limit: i64) -> Result<Vec<EventId>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT id FROM events
           WHERE thread_id IS NULL AND message_id IS NOT NULL AND status = 'scheduled'
           ORDER BY updated_at, id
           LIMIT $1"#,
        limit,
    )
    .fetch_all(pool)
    .await?)
}

pub struct ThreadSetup {
    pub channel_id: ChannelId,
    pub starter_id: Option<MessageId>,
    pub creator_id: UserId,
    pub title: String,
}

pub async fn claim_missing_thread(
    tx: &mut Transaction<'_, Postgres>,
    event_id: EventId,
) -> Result<Option<ThreadSetup>> {
    let row = sqlx::query!(
        r#"SELECT channel_id, thread_starter_message_id, creator_id, title FROM events
           WHERE id = $1 AND thread_id IS NULL AND message_id IS NOT NULL AND status = 'scheduled'
           FOR UPDATE SKIP LOCKED"#,
        event_id,
    )
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| {
        Ok(ThreadSetup {
            channel_id: ChannelId::new(decode_snowflake(row.channel_id)?),
            starter_id: row
                .thread_starter_message_id
                .map(|id| decode_snowflake(id).map(MessageId::new))
                .transpose()?,
            creator_id: UserId::new(decode_snowflake(row.creator_id)?),
            title: row.title,
        })
    })
    .transpose()
}

pub async fn list_missing_thread_controls(
    pool: &PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<EventId>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT id FROM events
           WHERE thread_id IS NOT NULL AND message_id IS NOT NULL
             AND thread_controls_message_id IS NULL AND status = 'scheduled'
             AND starts_at + coalesce(duration_minutes, 0) * interval '1 minute' > $1
           ORDER BY updated_at, id
           LIMIT $2"#,
        now,
        limit,
    )
    .fetch_all(pool)
    .await?)
}

pub async fn lock_event_posts(
    tx: &mut Transaction<'_, Postgres>,
    event_id: EventId,
) -> Result<Option<Event>> {
    let row = sqlx::query_as!(
        EventRow,
        r#"SELECT id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at
           FROM events WHERE id = $1 FOR NO KEY UPDATE"#,
        event_id,
    )
    .fetch_optional(&mut **tx)
    .await?;
    row.map(Event::try_from).transpose()
}

pub async fn claim_thread_event_post(
    tx: &mut Transaction<'_, Postgres>,
    event_id: EventId,
) -> Result<Option<Event>> {
    let row = sqlx::query_as!(
        EventRow,
        r#"SELECT id, guild_id, channel_id, message_id, thread_id,
             thread_controls_message_id, creator_id,
             title, description, location, starts_at, duration_minutes, tz,
             reminder_minutes, status AS "status: EventStatus", reminded_at,
             archived_at, created_at, updated_at
           FROM events
           WHERE id = $1 AND thread_id IS NOT NULL AND message_id IS NOT NULL
             AND thread_controls_message_id IS NULL AND status = 'scheduled'
           FOR UPDATE SKIP LOCKED"#,
        event_id,
    )
    .fetch_optional(&mut **tx)
    .await?;
    row.map(Event::try_from).transpose()
}

pub async fn record_thread_controls_attempt(
    tx: &mut Transaction<'_, Postgres>,
    event_id: EventId,
    message_id: Option<MessageId>,
) -> Result<()> {
    let message_id = message_id
        .map(|id| encode_snowflake(id.get()))
        .transpose()?;
    sqlx::query!(
        "UPDATE events SET thread_controls_message_id = $2, updated_at = clock_timestamp() WHERE id = $1",
        event_id,
        message_id,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn record_thread_attempt(
    tx: &mut Transaction<'_, Postgres>,
    event_id: EventId,
    starter_id: Option<MessageId>,
    thread_id: Option<ChannelId>,
) -> Result<()> {
    let starter_id = starter_id
        .map(|id| encode_snowflake(id.get()))
        .transpose()?;
    let thread_id = thread_id.map(|id| encode_snowflake(id.get())).transpose()?;
    sqlx::query!(
        "UPDATE events SET thread_starter_message_id = $2, thread_id = $3, updated_at = clock_timestamp() WHERE id = $1",
        event_id,
        starter_id,
        thread_id,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
