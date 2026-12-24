//! The time span a usage range covers: the hours of today, or the local days of the last 7 or 30 days.
use crate::time::{date_key, local_at, local_midnight};
use chrono::Days;

/// The ranges the usage report offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageRange {
    Today,
    Days7,
    Days30,
}

impl UsageRange {
    /// The range named `today`, `7d` or `30d`; None for any other name.
    pub fn parse(name: &str) -> Option<UsageRange> {
        match name {
            "today" => Some(UsageRange::Today),
            "7d" => Some(UsageRange::Days7),
            "30d" => Some(UsageRange::Days30),
            _ => None,
        }
    }
}

/// A range in milliseconds, with the bucket keys that cover it in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeWindow {
    pub start: i64,
    pub end: i64,
    pub keys: Vec<String>,
    pub hourly: bool,
}

/// The window for `range` as seen at `now`. Today runs from local midnight to now; the day ranges start at local midnight N-1 days back.
pub fn range_window(range: UsageRange, now: i64) -> RangeWindow {
    let today = local_at(now).date_naive();
    if range == UsageRange::Today {
        let day = date_key(today);
        let keys = (0..24).map(|hour| format!("{day}T{hour:02}")).collect();
        return RangeWindow {
            start: local_midnight(today).unwrap_or(now),
            end: now,
            keys,
            hourly: true,
        };
    }
    let length: usize = if range == UsageRange::Days7 { 7 } else { 30 };
    let back = u64::try_from(length - 1).unwrap_or(0);
    let first = today.checked_sub_days(Days::new(back)).unwrap_or(today);
    let keys = first.iter_days().take(length).map(date_key).collect();
    RangeWindow {
        start: local_midnight(first).unwrap_or(now),
        end: now,
        keys,
        hourly: false,
    }
}
