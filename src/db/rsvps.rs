use chrono::{DateTime, Utc};
use serenity::all::{GuildId, UserId};
use sqlx::{PgExecutor, PgPool};

use super::{DbError, EventId, Result, decode_snowflake, encode_snowflake};

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "rsvp_status", rename_all = "snake_case")]
pub enum RsvpStatus {
    Going,
    Maybe,
    No,
}

#[derive(Clone, Debug)]
// Mirrors the full table row; some columns have no reader yet.
#[allow(dead_code)]
pub struct Rsvp {
    pub event_id: EventId,
    pub user_id: UserId,
    pub status: RsvpStatus,
    pub updated_at: DateTime<Utc>,
}

struct RsvpRow {
    event_id: i64,
    user_id: i64,
    status: RsvpStatus,
    updated_at: DateTime<Utc>,
}

impl TryFrom<RsvpRow> for Rsvp {
    type Error = DbError;

    fn try_from(row: RsvpRow) -> Result<Self> {
        Ok(Rsvp {
            event_id: row.event_id,
            user_id: UserId::new(decode_snowflake(row.user_id)?),
            status: row.status,
            updated_at: row.updated_at,
        })
    }
}

/// Save the user's response and refresh updated_at. Return None if the event
/// is not scheduled in this guild.
pub async fn upsert(
    pool: &PgPool,
    guild_id: GuildId,
    event_id: EventId,
    user_id: UserId,
    status: RsvpStatus,
) -> Result<Option<Rsvp>> {
    let guild_id = encode_snowflake(guild_id.get())?;
    let user_id = encode_snowflake(user_id.get())?;
    let row = sqlx::query_as!(
        RsvpRow,
        r#"INSERT INTO rsvps (event_id, user_id, status)
           SELECT id, $3, $4 FROM events
           WHERE id = $1 AND guild_id = $2 AND status = 'scheduled' FOR SHARE
           ON CONFLICT (event_id, user_id)
           DO UPDATE SET status = EXCLUDED.status, updated_at = now()
           RETURNING event_id, user_id, status AS "status: RsvpStatus", updated_at"#,
        event_id,
        guild_id,
        user_id,
        status as RsvpStatus,
    )
    .fetch_optional(pool)
    .await?;
    row.map(Rsvp::try_from).transpose()
}

/// Return all RSVPs for one event in a stable order.
pub async fn list<'e>(executor: impl PgExecutor<'e>, event_id: EventId) -> Result<Vec<Rsvp>> {
    let rows = sqlx::query_as!(
        RsvpRow,
        r#"SELECT event_id, user_id, status AS "status: RsvpStatus", updated_at
           FROM rsvps WHERE event_id = $1 ORDER BY updated_at, user_id"#,
        event_id,
    )
    .fetch_all(executor)
    .await?;
    rows.into_iter().map(Rsvp::try_from).collect()
}
