//! The rules that keep a scheduled or queued run from starting twice, too often or from being lost.

use chrono::{FixedOffset, MappedLocalTime, NaiveDate, NaiveDateTime, TimeZone};
use dawsha_desktop::app::automation::tick;
use dawsha_desktop::app::App;
use dawsha_desktop::automation::saved::Schedule;
use dawsha_desktop::automation::schedules::{due, next_time};
use dawsha_desktop::settings::{self, Settings};
use std::time::Instant;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const NOW: i64 = 1_800_000_000_000;

fn saved(extra: &str) -> Settings {
    let text = format!(
        r#"{{"projects":[{{"id":"p","name":"One","folder":"C:\\Work\\one"}}],
        "scheduledRuns":[{{"id":"s","name":"Once","projectId":"p","agent":"claude","prompt":"go",
        "days":[],"hour":0,"minute":0,"worktree":false,"runs":[]{extra}}}]}}"#
    );
    settings::parse(&text).0
}

fn only(app: &App) -> Schedule {
    app.settings
        .automation
        .schedules()
        .next()
        .expect("one schedule")
        .clone()
}

fn app(settings: Settings) -> App {
    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    app
}

#[test]
fn a_new_schedule_is_stamped_and_does_not_fire() {
    let mut app = app(saved(&format!(r#","onceAt":{}"#, NOW - MINUTE)));
    let _ = tick(&mut app, NOW, Instant::now());
    assert!(only(&app).runs.is_empty());
    assert_eq!(only(&app).last_checked_at, Some(NOW));
}

#[test]
fn a_due_run_is_recorded_once() {
    let extra = format!(
        r#","onceAt":{},"lastCheckedAt":{}"#,
        NOW - MINUTE,
        NOW - HOUR
    );
    let mut app = app(saved(&extra));
    let _ = tick(&mut app, NOW, Instant::now());
    let _ = tick(&mut app, NOW + 2 * MINUTE, Instant::now());
    assert_eq!(only(&app).runs.len(), 1);
}

#[test]
fn nothing_starts_when_the_record_cannot_be_saved() {
    let extra = format!(
        r#","onceAt":{},"lastCheckedAt":{}"#,
        NOW - MINUTE,
        NOW - HOUR
    );
    let mut app = app(saved(&extra));
    // A file where the folder should be makes every save fail.
    app.settings_file = std::env::current_exe()
        .ok()
        .map(|exe| exe.join("settings.json"));
    let _ = tick(&mut app, NOW, Instant::now());
    assert!(only(&app).runs.is_empty());
    assert!(app.unsent.is_empty());
    assert!(app.status.contains("no scheduled run was started"));
}

#[test]
fn after_a_long_sleep_at_most_one_run_is_missed_and_only_within_twelve_hours() {
    let mut every_day = only(&app(saved(r#","onceAt":1"#)));
    every_day.once_at = None;
    every_day.days = (0..7).collect();
    every_day.hour = 9;
    every_day.last_checked_at = Some(NOW - 72 * HOUR);
    let zone = FixedOffset::east_opt(0).expect("utc");
    assert_eq!(due([&every_day], NOW, &zone).len(), 1);
    let mut once = only(&app(saved(&format!(r#","onceAt":{}"#, NOW - 13 * HOUR))));
    once.last_checked_at = Some(NOW - 72 * HOUR);
    assert!(due([&once], NOW, &zone).is_empty());
}

/// Central European time in 2026: the clock jumps on 29 March and falls back on 25 October, at 01:00 UTC.
#[derive(Debug, Clone, Copy)]
struct Europe;

fn at(month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, month, day)
        .and_then(|d| d.and_hms_opt(hour, minute, 0))
        .expect("date")
}

fn hours(n: i32) -> FixedOffset {
    FixedOffset::east_opt(n * 3600).expect("offset")
}

impl TimeZone for Europe {
    type Offset = FixedOffset;

    fn from_offset(_: &FixedOffset) -> Self {
        Self
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> MappedLocalTime<FixedOffset> {
        self.offset_from_local_datetime(&local.and_hms_opt(0, 0, 0).expect("midnight"))
    }

    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> MappedLocalTime<FixedOffset> {
        let fits: Vec<FixedOffset> = [hours(2), hours(1)]
            .into_iter()
            .filter(|offset| {
                let utc = *local - chrono::Duration::seconds(offset.local_minus_utc().into());
                self.offset_from_utc_datetime(&utc) == *offset
            })
            .collect();
        match fits[..] {
            [one] => MappedLocalTime::Single(one),
            [first, second] => MappedLocalTime::Ambiguous(first, second),
            _ => MappedLocalTime::None,
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
        self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).expect("midnight"))
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        if *utc >= at(3, 29, 1, 0) && *utc < at(10, 25, 1, 0) {
            hours(2)
        } else {
            hours(1)
        }
    }
}

#[test]
fn the_days_the_clock_changes_run_once() {
    let mut sundays = only(&app(saved(r#","onceAt":1"#)));
    sundays.once_at = None;
    sundays.days = vec![0];
    (sundays.hour, sundays.minute) = (2, 30);
    let utc = |m, d, h, min| at(m, d, h, min).and_utc().timestamp_millis();
    // 02:30 does not exist: it moves to 03:30.
    assert_eq!(
        next_time(&sundays, utc(3, 28, 0, 0), &Europe),
        Some(utc(3, 29, 1, 30))
    );
    // 02:30 happens twice: the first one runs, the second does not.
    let first = utc(10, 25, 0, 30);
    assert_eq!(next_time(&sundays, utc(10, 24, 0, 0), &Europe), Some(first));
    assert_eq!(next_time(&sundays, first, &Europe), Some(utc(11, 1, 1, 30)));
}

#[test]
fn an_entry_that_cannot_be_read_stays_in_the_file() {
    let text = r#"{"scheduledRuns":[{"id":"bad","agent":"claude","mystery":1}],
        "queuedPrompts":[{"id":"q","projectId":"p","prompt":"go","state":"paused"}]}"#;
    let (settings, warnings) = settings::parse(text);
    let written: serde_json::Value =
        serde_json::from_str(&settings::to_json(&settings)).expect("json");
    assert_eq!(written["scheduledRuns"][0]["mystery"], 1);
    assert_eq!(written["queuedPrompts"][0]["state"], "paused");
    assert_eq!(settings.automation.unread(), 2);
    assert_eq!(warnings.len(), 2);
}
