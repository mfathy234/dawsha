//! Wall-clock helpers: epoch milliseconds, and UTC dates and times for export stamps and file names.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MILLIS_PER_DAY: i64 = 86_400_000;

/// A UTC calendar date and clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcDateTime {
    /// Four-digit year.
    pub year: i64,
    /// Month from 1 to 12.
    pub month: i64,
    /// Day of the month from 1 to 31.
    pub day: i64,
    /// Hour from 0 to 23.
    pub hour: i64,
    /// Minute from 0 to 59.
    pub minute: i64,
    /// Second from 0 to 59.
    pub second: i64,
    /// Millisecond from 0 to 999.
    pub millis: i64,
}

/// Milliseconds since the Unix epoch right now.
pub fn now_millis() -> i64 {
    millis_since_epoch(SystemTime::now())
}

/// Milliseconds since the Unix epoch; times before it count as zero.
pub fn millis_since_epoch(time: SystemTime) -> i64 {
    let elapsed = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

/// The UTC calendar date and clock time of `time`.
pub fn utc_date_time(time: SystemTime) -> UtcDateTime {
    let total = millis_since_epoch(time);
    let (year, month, day) = civil_from_days(total.div_euclid(MILLIS_PER_DAY));
    let in_day = total.rem_euclid(MILLIS_PER_DAY);
    UtcDateTime {
        year,
        month,
        day,
        hour: in_day / 3_600_000,
        minute: in_day / 60_000 % 60,
        second: in_day / 1_000 % 60,
        millis: in_day % 1_000,
    }
}

/// The UTC time of `time` in ISO-8601 form, such as `2026-10-05T12:00:00.000Z`.
pub fn iso_utc(time: SystemTime) -> String {
    let stamp = utc_date_time(time);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second, stamp.millis
    )
}

/// Year, month and day for a count of days since 1970-01-01 (proleptic Gregorian calendar).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
