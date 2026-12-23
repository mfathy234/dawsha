//! Unix timestamp parsing and five-field UTC cron descriptions.

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, Utc};

/// Parsed timestamp with milliseconds and ISO UTC text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timestamp {
    /// Unix time in milliseconds.
    pub ms: i64,
    /// Unix time in whole seconds.
    pub seconds: i64,
    /// ISO 8601 representation in UTC.
    pub iso: String,
    /// UTC date representation.
    pub utc: String,
    /// Local date and time representation.
    pub local: String,
    /// Relative time from the supplied reference time.
    pub relative: String,
    /// Detected input kind: `seconds`, `milliseconds`, `date`, or `now`.
    pub detected: String,
}
/// Cron explanation and upcoming UTC run times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronDescription {
    /// Human readable schedule description.
    pub description: String,
    /// Upcoming matching times as Unix milliseconds in UTC.
    pub runs_ms: Vec<i64>,
}

/// Parses `now`, Unix seconds, Unix milliseconds, or an RFC3339/UTC date.
pub fn parse_timestamp(input: &str, now_ms: i64) -> Result<Timestamp, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err("Enter a Unix timestamp (seconds or ms) or a date string.".into());
    }
    let (ms, detected) = if value.eq_ignore_ascii_case("now") {
        (now_ms, "now")
    } else if let Ok(number) = value.parse::<f64>() {
        if !number.is_finite() || number.abs() > 8.64e15 {
            return Err("Timestamp number is out of range.".into());
        }
        if number.abs() >= 1e11 {
            (
                number
                    .trunc()
                    .to_string()
                    .parse::<i64>()
                    .map_err(|_| "Timestamp number is out of range.".to_string())?,
                "milliseconds",
            )
        } else {
            (
                (number * 1000.0)
                    .round()
                    .to_string()
                    .parse::<i64>()
                    .map_err(|_| "Timestamp number is out of range.".to_string())?,
                "seconds",
            )
        }
    } else {
        let parsed = parse_date(value)
            .ok_or_else(|| "Could not parse this timestamp or date string.".to_string())?;
        (parsed, "date")
    };
    let date = DateTime::<Utc>::from_timestamp_millis(ms)
        .ok_or_else(|| "Date is outside the valid JavaScript Date range.".to_string())?;
    let local = date.with_timezone(&Local);
    Ok(Timestamp {
        ms,
        seconds: ms.div_euclid(1000),
        iso: date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        utc: date.format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        local: local_text(&local),
        relative: relative_time(ms, now_ms),
        detected: detected.into(),
    })
}

/// A local date and time the way the released app shows it: `12/22/2026, 3:04:05 PM`.
pub fn local_text<Tz: chrono::TimeZone>(date: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    date.format("%-m/%-d/%Y, %-I:%M:%S %p").to_string()
}

/// The forms `Date.parse` reads most often: ISO with a zone, RFC 2822, a date alone (UTC) and a
/// date with a time and no zone (local time).
fn parse_date(value: &str) -> Option<i64> {
    if let Ok(date) =
        DateTime::parse_from_rfc3339(value).or_else(|_| DateTime::parse_from_rfc2822(value))
    {
        return Some(date.timestamp_millis());
    }
    if let Ok(day) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Some(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis());
    }
    [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M",
    ]
    .iter()
    .find_map(|format| NaiveDateTime::parse_from_str(value, format).ok())
    .and_then(|naive| naive.and_local_timezone(Local).earliest())
    .map(|date| date.timestamp_millis())
}

fn relative_time(ms: i64, now_ms: i64) -> String {
    let delta = (ms.saturating_sub(now_ms))
        .saturating_add(500)
        .div_euclid(1000);
    let span = delta.unsigned_abs();
    let (unit, label) = [
        (86_400, "day"),
        (3_600, "hour"),
        (60, "minute"),
        (1, "second"),
    ]
    .into_iter()
    .find(|(unit, _)| span >= *unit)
    .unwrap_or((1, "second"));
    if span == 0 {
        return "now".into();
    }
    let count = span / unit;
    let wording = format!("{count} {label}{}", if count == 1 { "" } else { "s" });
    if delta > 0 {
        format!("in {wording}")
    } else {
        format!("{wording} ago")
    }
}
