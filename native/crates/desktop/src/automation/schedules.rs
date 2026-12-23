//! When a scheduled run is due. The clock and the time zone are parameters, so the days the clock changes
//! can be tested. Times are milliseconds since 1970.

use super::saved::{Agent, Schedule};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, Offset, TimeZone};

/// How far back a missed run is still started.
pub const LOOKBACK_MS: i64 = 12 * 60 * 60_000;
/// How many run records a schedule keeps.
pub const MAX_RUN_RECORDS: usize = 20;
const DAY_NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// A wall-clock time as an instant, the way JavaScript's `Date` reads it: a time the clock skips moves
/// forward by the skipped hour, and a time that happens twice is the first one.
pub fn instant<Z: TimeZone>(zone: &Z, local: NaiveDateTime) -> Option<i64> {
    let both = zone.from_local_datetime(&local);
    if let (Some(first), Some(second)) = (both.clone().earliest(), both.latest()) {
        return Some(first.timestamp_millis().min(second.timestamp_millis()));
    }
    let before = zone
        .from_local_datetime(&(local - Duration::days(1)))
        .earliest()?;
    let offset = before.offset().fix().local_minus_utc();
    Some(
        (local - Duration::seconds(offset.into()))
            .and_utc()
            .timestamp_millis(),
    )
}

fn date_of<Z: TimeZone>(zone: &Z, at: i64) -> Option<NaiveDate> {
    let moment = DateTime::from_timestamp_millis(at)?;
    Some(moment.with_timezone(zone).date_naive())
}

/// The next time the schedule would run after `after`, or None when it never will.
pub fn next_time<Z: TimeZone>(schedule: &Schedule, after: i64, zone: &Z) -> Option<i64> {
    if let Some(once) = schedule.once_at {
        return (once > after).then_some(once);
    }
    if schedule.days.is_empty() {
        return None;
    }
    let base = date_of(zone, after)?;
    (0..=7).find_map(|offset| {
        let day = base.checked_add_signed(Duration::days(offset))?;
        let weekday = day.weekday().num_days_from_sunday() as u8;
        if !schedule.days.contains(&weekday) {
            return None;
        }
        let local = day.and_hms_opt(schedule.hour.into(), schedule.minute.into(), 0)?;
        instant(zone, local).filter(|at| *at > after)
    })
}

/// The one run missed since the schedule was last checked, no further back than the lookback.
pub fn missed<Z: TimeZone>(schedule: &Schedule, now: i64, checked: i64, zone: &Z) -> Option<i64> {
    let lower = checked.max(now.saturating_sub(LOOKBACK_MS));
    next_time(schedule, lower, zone).filter(|at| *at <= now)
}

/// The enabled schedules with a run to start now. One never checked is stamped first and does not fire,
/// and an occurrence that already ran is not repeated.
pub fn due<'a, Z: TimeZone>(
    schedules: impl IntoIterator<Item = &'a Schedule>,
    now: i64,
    zone: &Z,
) -> Vec<(String, i64)> {
    schedules
        .into_iter()
        .filter(|schedule| schedule.enabled)
        .filter_map(|schedule| {
            let at = missed(schedule, now, schedule.last_checked_at?, zone)?;
            let ran = schedule.last_run_at.is_some_and(|last| last >= at);
            (!ran).then(|| (schedule.id.clone(), at))
        })
        .collect()
}

/// "Mon, Wed at 09:00", "Every day at 09:05" or "Once, Nov 9, 09:00".
pub fn describe<Z: TimeZone>(schedule: &Schedule, zone: &Z, clock: &str) -> String
where
    Z::Offset: std::fmt::Display,
{
    if let Some(once) = schedule.once_at {
        return format!("Once, {}", when_text(once, zone, clock));
    }
    let mut days = schedule.days.clone();
    days.sort_unstable();
    days.dedup();
    let label = if days.len() == 7 {
        "Every day".to_string()
    } else {
        days.iter()
            .filter_map(|day| DAY_NAMES.get(usize::from(*day)).copied())
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("{label} at {:02}:{:02}", schedule.hour, schedule.minute)
}

/// "Nov 9, 09:00" in the given zone, with the system's clock pattern.
pub fn when_text<Z: TimeZone>(at: i64, zone: &Z, clock: &str) -> String
where
    Z::Offset: std::fmt::Display,
{
    DateTime::from_timestamp_millis(at).map_or_else(String::new, |moment| {
        moment
            .with_timezone(zone)
            .format(&format!("%b %-d, {clock}"))
            .to_string()
    })
}

/// Electron's name of an agent.
pub fn agent_label(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
    }
}
