use chrono::{DateTime, Utc};
use serenity::all::UserId;
use sqlx::PgPool;

use super::{EventId, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "rsvp_status", rename_all = "snake_case")]
pub enum RsvpStatus {
    Going,
    Maybe,
    No,
}

#[derive(Clone, Debug)]
pub struct Rsvp {
    pub event_id: EventId,
    pub user_id: UserId,
    pub status: RsvpStatus,
    pub updated_at: DateTime<Utc>,
}

/// Save the user's response and refresh updated_at. Return None if the event
/// no longer exists or is no longer scheduled.
pub async fn upsert(
    pool: &PgPool,
    event_id: EventId,
    user_id: UserId,
    status: RsvpStatus,
) -> Result<Option<Rsvp>> {
    todo!()
}

/// Return all RSVPs for one event in a stable order.
pub async fn list(pool: &PgPool, event_id: EventId) -> Result<Vec<Rsvp>> {
    todo!()
}
