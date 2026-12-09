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

/// Normalize input for interim. Return None for input that interim could
/// panic on or that carries its own offset or zone. The event timezone is the
/// only zone source.
fn normalize_when(input: &str) -> Option<String> {
    let lower = input.to_ascii_lowercase();
    // interim asserts lowercase ASCII internally and panics on other input.
    // Panics abort the process in release builds.
    let allowed =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, ' ' | ':' | '-' | '/' | '.' | ',');
    if !lower.chars().all(|c| c.is_ascii_whitespace() || allowed(c)) {
        return None;
    }
    let has_zone = lower.split_whitespace().any(|token| {
        matches!(token, "z" | "utc" | "gmt")
            || token.starts_with('-')
            || (token.ends_with('z')
                && token
                    .chars()
                    .rev()
                    .nth(1)
                    .is_some_and(|c| c.is_ascii_digit()))
            || token.ends_with("utc")
            || token.ends_with("gmt")
            || (token.contains(':') && token.contains('-'))
            || token
                .char_indices()
                .any(|(i, c)| c == '-' && token[..i].ends_with(|p: char| p.is_ascii_alphabetic()))
    });
    if has_zone {
        return None;
    }
    let mut tokens: Vec<String> = lower
        .split_whitespace()
        .map(|token| strip_ordinal(token).to_owned())
        .collect();
    // interim reads "december 31" but not "31 december" without a year.
    if tokens.len() >= 2 && is_day(&tokens[0]) && is_month(tokens[1].trim_end_matches(',')) {
        tokens.swap(0, 1);
    }
    Some(tokens.join(" "))
}

/// Turn "31st" into "31". Leave other tokens unchanged.
fn strip_ordinal(token: &str) -> &str {
    let digits = token.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == ',');
    let suffix = &token[digits.len()..];
    let suffix = suffix.trim_end_matches(',');
    if !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && matches!(suffix, "st" | "nd" | "rd" | "th")
    {
        digits
    } else {
        token
    }
}

fn is_day(token: &str) -> bool {
    token.parse::<u32>().is_ok_and(|d| (1..=31).contains(&d))
}

fn is_month(token: &str) -> bool {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    token.len() >= 3 && MONTHS.iter().any(|m| token.starts_with(m))
}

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
    let normalized = normalize_when(input).ok_or(TimeParseError::InvalidWhen)?;
    // interim accepts "2 hours" but not "in 2 hours".
    let input = match normalized.strip_prefix("in ") {
        Some(rest) if !rest.is_empty() => rest,
        _ => normalized.as_str(),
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
    fn ordinal_and_day_first_dates() {
        let now = now();
        let expected = Ok(utc(2026, 12, 31, 19, 0));
        for input in [
            "december 31st 7pm",
            "december 31 7pm",
            "31 dec 7pm",
            "31st december 7pm",
            "31 december 19:00",
        ] {
            assert_eq!(parse_when(input, chrono_tz::UTC, now), expected, "{input}");
        }
    }

    #[test]
    fn uppercase_and_odd_input_does_not_panic() {
        let ok = utc(2026, 12, 20, 9, 0);
        for input in ["2026-12-20 9 AM", "2026-12-20 9 Am", "2026-12-20 9 pM"] {
            let r = parse_when(input, Lisbon, now());
            assert!(r == Ok(ok) || r == Ok(utc(2026, 12, 20, 21, 0)), "{input}");
        }
        assert!(parse_when("Friday 8PM", Lisbon, now()).is_ok());
        for input in ["ünï 9am", "friday 8 p.m.", "9 ß", "tomorrow\u{0}", "😀"] {
            assert_eq!(
                parse_when(input, Lisbon, now()),
                Err(TimeParseError::InvalidWhen),
                "{input}"
            );
        }
    }

    #[test]
    fn explicit_offset_or_zone_rejected() {
        for input in [
            "2026-12-20 21:00:00+02:00",
            "2026-12-20 21:00:00-02:00",
            "2026-12-20 21:00 -0200",
            "2026-12-20 21:00Z",
            "2026-12-20 21:00 Z",
            "2026-12-20 21:00 UTC",
            "2026-12-20 21:00 utc",
            "2026-12-20 21:00 GMT",
            "tomorrow 9am-02:00",
        ] {
            assert_eq!(
                parse_when(input, Lisbon, now()),
                Err(TimeParseError::InvalidWhen),
                "{input}"
            );
        }
    }

    #[test]
    fn in_prefix_is_case_and_whitespace_insensitive() {
        let expected = parse_when("in 2 hours", Lisbon, now());
        assert!(expected.is_ok());
        for input in ["In 2 hours", "IN 2 HOURS", "in\t2 hours", "  in   2 hours "] {
            assert_eq!(parse_when(input, Lisbon, now()), expected, "{input}");
        }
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
