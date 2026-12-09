use chrono::{DateTime, LocalResult, TimeZone, Utc};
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

const MAX_DURATION_MINUTES: u64 = 7 * 24 * 60;

/// Parse English relative or absolute input in the given timezone and return
/// UTC. Use now as the reference and reject results at or before now.
pub fn parse_when(
    input: &str,
    tz: Tz,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, TimeParseError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(TimeParseError::InvalidWhen);
    }
    // interim accepts "2 hours" but not "in 2 hours".
    let input = match input.strip_prefix("in ") {
        Some(rest) if !rest.trim().is_empty() => rest.trim(),
        _ => input,
    };
    // Parse against a UTC-tagged wall clock so interim never resolves DST
    // gaps or overlaps itself. We localize the naive result below.
    let local_now = now.with_timezone(&tz).naive_local().and_utc();
    let parsed = interim::parse_date_string(input, local_now, interim::Dialect::Uk)
        .map_err(|_| TimeParseError::InvalidWhen)?;
    let result = match tz.from_local_datetime(&parsed.naive_utc()) {
        LocalResult::Single(dt) => dt,
        LocalResult::None => return Err(TimeParseError::NonexistentLocalTime),
        LocalResult::Ambiguous(..) => return Err(TimeParseError::AmbiguousLocalTime),
    }
    .with_timezone(&Utc);
    if result <= now {
        return Err(TimeParseError::NotFuture);
    }
    Ok(result)
}

/// Parse an optional humantime duration to whole minutes. Blank input is None.
pub fn parse_duration(input: Option<&str>) -> Result<Option<i32>, TimeParseError> {
    let Some(input) = input.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let duration = humantime::parse_duration(input).map_err(|_| TimeParseError::InvalidDuration)?;
    let secs = duration.as_secs();
    if secs == 0 || secs % 60 != 0 || duration.subsec_nanos() != 0 {
        return Err(TimeParseError::InvalidDuration);
    }
    let minutes = secs / 60;
    if minutes > MAX_DURATION_MINUTES {
        return Err(TimeParseError::DurationOutOfRange);
    }
    i32::try_from(minutes)
        .map(Some)
        .map_err(|_| TimeParseError::DurationOutOfRange)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::{America::New_York, Europe::Lisbon};

    fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
    }

    // Wednesday 2026-12-09 12:00 UTC
    fn now() -> DateTime<Utc> {
        utc(2026, 12, 9, 12, 0)
    }

    #[test]
    fn absolute() {
        assert_eq!(
            parse_when(" 2026-12-20 21:00 ", Lisbon, now()),
            Ok(utc(2026, 12, 20, 21, 0))
        );
    }

    #[test]
    fn relative_friday() {
        assert_eq!(
            parse_when("friday 8pm", Lisbon, now()),
            Ok(utc(2026, 12, 11, 20, 0))
        );
    }

    #[test]
    fn relative_tomorrow() {
        assert_eq!(
            parse_when("tomorrow 9am", Lisbon, now()),
            Ok(utc(2026, 12, 10, 9, 0))
        );
    }

    #[test]
    fn in_two_hours() {
        assert_eq!(
            parse_when("in 2 hours", Lisbon, now()),
            Ok(utc(2026, 12, 9, 14, 0))
        );
    }

    #[test]
    fn timezones_differ() {
        assert_eq!(
            parse_when("2026-12-20 21:00", New_York, now()),
            Ok(utc(2026, 12, 21, 2, 0))
        );
    }

    #[test]
    fn blank_and_garbage() {
        assert_eq!(
            parse_when("  ", Lisbon, now()),
            Err(TimeParseError::InvalidWhen)
        );
        assert_eq!(
            parse_when("blah", Lisbon, now()),
            Err(TimeParseError::InvalidWhen)
        );
    }

    #[test]
    fn past_and_equal_rejected() {
        assert_eq!(
            parse_when("2026-12-01 10:00", Lisbon, now()),
            Err(TimeParseError::NotFuture)
        );
        assert_eq!(
            parse_when("2026-12-09 12:00", Lisbon, now()),
            Err(TimeParseError::NotFuture)
        );
    }

    #[test]
    fn dst_gap() {
        assert_eq!(
            parse_when("2026-03-29 01:30", Lisbon, utc(2026, 3, 1, 0, 0)),
            Err(TimeParseError::NonexistentLocalTime)
        );
    }

    #[test]
    fn dst_overlap() {
        assert_eq!(
            parse_when("2026-10-25 01:30", Lisbon, utc(2026, 10, 1, 0, 0)),
            Err(TimeParseError::AmbiguousLocalTime)
        );
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration(Some("2h")), Ok(Some(120)));
        assert_eq!(parse_duration(Some("90m")), Ok(Some(90)));
        assert_eq!(parse_duration(Some("1h 30m")), Ok(Some(90)));
        assert_eq!(parse_duration(Some("  ")), Ok(None));
        assert_eq!(parse_duration(None), Ok(None));
        assert_eq!(parse_duration(Some("7d")), Ok(Some(10080)));
        assert_eq!(
            parse_duration(Some("0m")),
            Err(TimeParseError::InvalidDuration)
        );
        assert_eq!(
            parse_duration(Some("30s")),
            Err(TimeParseError::InvalidDuration)
        );
        assert_eq!(
            parse_duration(Some("90s")),
            Err(TimeParseError::InvalidDuration)
        );
        assert_eq!(
            parse_duration(Some("8d")),
            Err(TimeParseError::DurationOutOfRange)
        );
        assert_eq!(
            parse_duration(Some("garbage")),
            Err(TimeParseError::InvalidDuration)
        );
    }
}
