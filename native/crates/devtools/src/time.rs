//! Unix timestamp parsing and five-field UTC cron descriptions.

use chrono::{DateTime, Local, NaiveDateTime, Utc};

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
        let parsed = DateTime::parse_from_rfc3339(value)
            .map(|date| date.timestamp_millis())
            .or_else(|_| {
                NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
                    .map(|date| date.and_utc().timestamp_millis())
            })
            .map_err(|_| "Could not parse this timestamp or date string.".to_string())?;
        (parsed, "date")
    };
    let date = DateTime::<Utc>::from_timestamp_millis(ms)
        .ok_or_else(|| "Date is outside the valid JavaScript Date range.".to_string())?;
    let local = date.with_timezone(&Local);
    Ok(Timestamp {
        ms,
        seconds: ms.div_euclid(1000),
        iso: date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        utc: date.to_rfc2822(),
        local: local.format("%Y-%m-%d %H:%M:%S").to_string(),
        relative: relative_time(ms, now_ms),
        detected: detected.into(),
    })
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

/// Describes a five-field cron expression and returns upcoming UTC minute matches.
pub fn describe_cron(
    expression: &str,
    from_ms: i64,
    count: usize,
) -> Result<CronDescription, String> {
    let clean = expression.split_whitespace().collect::<Vec<_>>().join(" ");
    let fields: Vec<&str> = clean.split(' ').collect();
    if clean.is_empty() {
        return Err("Enter a 5-field cron expression (min hour day month weekday).".into());
    }
    if fields.len() != 5 {
        return Err(format!(
            "Expected 5 cron fields (min hour dom month dow), got {}.",
            fields.len()
        ));
    }
    let ranges = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];
    let parsed: Vec<Vec<u32>> = fields
        .iter()
        .zip(ranges)
        .map(|(field, (min, max))| parse_field(field, min, max))
        .collect::<Result<_, _>>()?;
    let start = DateTime::<Utc>::from_timestamp_millis(from_ms)
        .ok_or_else(|| "Invalid start date.".to_string())?
        .timestamp()
        .div_euclid(60)
        * 60
        + 60;
    let mut runs = Vec::new();
    let end = start.saturating_add(28 * 366 * 24 * 60 * 60);
    let mut cursor = start;
    while cursor < end && runs.len() < count.min(50) {
        let Some(date) = DateTime::<Utc>::from_timestamp(cursor, 0) else {
            return Err("Invalid start date.".into());
        };
        let dom = parsed[2].contains(&date.day());
        let dow = parsed[4].contains(&date.weekday().num_days_from_sunday());
        let day_match = if fields[2] != "*" && fields[4] != "*" {
            dom || dow
        } else {
            dom && dow
        };
        if parsed[3].contains(&date.month())
            && day_match
            && parsed[1].contains(&date.hour())
            && parsed[0].contains(&date.minute())
        {
            runs.push(cursor.saturating_mul(1000));
        }
        cursor = cursor.saturating_add(60);
    }
    if !runs.is_empty() && fields.iter().all(|field| *field == "*") {
        return Ok(CronDescription {
            description: "Every minute (UTC)".into(),
            runs_ms: runs,
        });
    }
    if runs.is_empty() && count > 0 {
        return Err("No matching run dates found within the next 28 years.".into());
    }
    Ok(CronDescription {
        description: format!(
            "At {} {} {} {} {} (UTC)",
            fields[0], fields[1], fields[2], fields[3], fields[4]
        ),
        runs_ms: runs,
    })
}

fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>, String> {
    let mut values = Vec::new();
    for part in field.split(',') {
        if part.is_empty() {
            return Err("Cron fields cannot contain empty items.".into());
        }
        let pieces: Vec<&str> = part.split('/').collect();
        if pieces.len() > 2 {
            return Err("Invalid cron step syntax.".into());
        }
        let step = if pieces.len() == 2 {
            pieces[1]
                .parse::<u32>()
                .ok()
                .filter(|step| *step > 0)
                .ok_or_else(|| "Cron steps must be positive whole numbers.".to_string())?
        } else {
            1
        };
        let base = pieces[0];
        let (first, last) = if base == "*" {
            (min, max)
        } else if let Some((a, b)) = base.split_once('-') {
            (
                a.parse::<u32>()
                    .map_err(|_| "Invalid cron range.".to_string())?,
                b.parse::<u32>()
                    .map_err(|_| "Invalid cron range.".to_string())?,
            )
        } else {
            let one = base
                .parse::<u32>()
                .map_err(|_| "Invalid cron value.".to_string())?;
            (one, if pieces.len() == 2 { max } else { one })
        };
        if first < min || last > max || first > last {
            return Err(format!("Cron values must be between {min} and {max}."));
        }
        let mut value = first;
        while value <= last {
            values.push(if value == 7 && max == 7 { 0 } else { value });
            match value.checked_add(step) {
                Some(next) => value = next,
                None => break,
            }
        }
    }
    values.sort_unstable();
    values.dedup();
    Ok(values)
}

use chrono::{Datelike, Timelike};
