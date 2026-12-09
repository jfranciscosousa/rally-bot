#![allow(dead_code, unused_variables)] // S1 removes these allowances when it implements parsing.

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TimeParseError {
    #[error("Enter a date and time, such as 'friday 8pm' or '2026-12-20 21:00'")]
    InvalidWhen,
    #[error("This local time does not exist due to a clock change")]
    NonexistentLocalTime,
    #[error("This local time is ambiguous due to a clock change")]
    AmbiguousLocalTime,
    #[error("The event must start in the future")]
    NotFuture,
    #[error("Enter a duration in whole minutes, such as '2h' or '90m'")]
    InvalidDuration,
    #[error("The duration is too long")]
    DurationOutOfRange,
}

/// Parse English relative or absolute input in the given timezone and return
/// UTC. Use now as the reference and reject results at or before now.
pub fn parse_when(
    input: &str,
    tz: Tz,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, TimeParseError> {
    todo!()
}

/// Parse an optional humantime duration to whole minutes. Blank input is None.
pub fn parse_duration(input: Option<&str>) -> Result<Option<i32>, TimeParseError> {
    todo!()
}
