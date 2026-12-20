//! Local-time helpers: day and hour keys, millisecond timestamps, and the times agent files record.
use chrono::{
    DateTime, Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc,
};
use serde_json::Value;

/// The largest millisecond value a JavaScript date holds; larger numbers are not timestamps.
const MAX_MILLIS: f64 = 8.64e15;
/// Numbers below this are whole seconds rather than milliseconds.
const SECONDS_CUTOFF: f64 = 100_000_000_000.0;

/// A millisecond number as an integer; None when it is not finite or not a date.
pub fn to_millis(value: f64) -> Option<i64> {
    if !value.is_finite() || value.abs() > MAX_MILLIS {
        return None;
    }
    Some(value.round() as i64)
}

/// The local date and time of a millisecond timestamp.
pub fn local_at(ms: i64) -> DateTime<Local> {
    Local
        .timestamp_millis_opt(ms)
        .earliest()
        .unwrap_or_else(|| DateTime::<Utc>::UNIX_EPOCH.with_timezone(&Local))
}

/// `YYYY-MM-DD` for a local date.
pub fn date_key(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// `YYYY-MM-DD` for the local day a timestamp falls on.
pub fn day_key(ms: i64) -> String {
    date_key(local_at(ms).date_naive())
}

/// `YYYY-MM-DDTHH` for the local hour a timestamp falls in.
pub fn hour_key(ms: i64) -> String {
    let at = local_at(ms);
    format!("{}T{:02}", date_key(at.date_naive()), at.hour())
}

/// The date a `YYYY-MM-DD` key names.
pub fn key_date(day: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()
}

/// The millisecond at which a local date and time starts; None inside a daylight-saving gap.
pub fn local_ms(naive: NaiveDateTime) -> Option<i64> {
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|at| at.timestamp_millis())
}

/// The start of a local day, in milliseconds.
pub fn local_midnight(date: NaiveDate) -> Option<i64> {
    local_ms(date.and_time(NaiveTime::MIN))
}

/// The start of an hour key (`YYYY-MM-DDTHH`), in milliseconds.
pub fn hour_start(hour: &str) -> Option<i64> {
    let (day, hh) = hour.split_once('T')?;
    let date = key_date(day)?;
    let hours: u32 = hh.parse().ok()?;
    local_ms(date.and_hms_opt(hours, 0, 0)?)
}

/// A time as an agent record writes it: a number of seconds or milliseconds, or an ISO date text.
pub fn parse_time(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => {
            let raw = number.as_f64()?;
            let millis = if raw < SECONDS_CUTOFF {
                raw * 1000.0
            } else {
                raw
            };
            to_millis(millis)
        }
        Value::String(text) => parse_text_time(text),
        _ => None,
    }
}

/// An ISO date with an offset, or without one (read as local time).
fn parse_text_time(text: &str) -> Option<i64> {
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Some(at.timestamp_millis());
    }
    let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    local_ms(naive)
}

/// The Monday on or before a local date.
pub fn monday_of(date: NaiveDate) -> NaiveDate {
    date - chrono::Duration::days(i64::from(date.weekday().num_days_from_monday()))
}
