#![allow(dead_code)] // Callers arrive in later slices; remove when the db layer is wired in.

pub mod events;
pub mod rsvps;
pub mod settings;

pub use events::{Event, EventId, EventStatus};
pub use rsvps::{Rsvp, RsvpStatus};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error("Discord ID {0} does not fit in a positive Postgres BIGINT")]
    InvalidSnowflake(u64),
    #[error("Stored Discord ID {0} is not positive")]
    InvalidStoredSnowflake(i64),
    #[error("Unknown timezone in Postgres: {0}")]
    InvalidStoredTimezone(String),
}

pub type Result<T> = std::result::Result<T, DbError>;

/// Convert a Serenity ID's numeric value to a positive Postgres BIGINT.
fn encode_snowflake(id: u64) -> Result<i64> {
    match i64::try_from(id) {
        Ok(value) if value > 0 => Ok(value),
        _ => Err(DbError::InvalidSnowflake(id)),
    }
}

/// Validate a Postgres BIGINT before passing it to a Serenity ID constructor.
fn decode_snowflake(id: i64) -> Result<u64> {
    u64::try_from(id)
        .ok()
        .filter(|value| *value > 0)
        .ok_or(DbError::InvalidStoredSnowflake(id))
}

#[cfg(test)]
mod tests;
