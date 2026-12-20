//! Ported from tests/unit/workDashboard.test.ts: classification, calendar periods, aggregation, active time, tickets and stepping.

use chrono::{Local, TimeZone};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{
    active_ms, aggregate_work, classify_work, shift_anchor, ticket_from_branch, work_window,
    WorkItem, WorkPeriod, WorkType,
};

fn at(day: u32, hour: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, 0, 0)
        .earliest()
        .expect("a local time that exists")
        .timestamp_millis()
}

fn now() -> i64 {
    at(16, 12)
}

fn item(id: &str) -> WorkItem {
    WorkItem {
        id: id.to_string(),
        title: id.to_string(),
        project_id: "a".to_string(),
        project: "Alpha".to_string(),
        worktree: None,
        kind: WorkType::Feature,
        agent: Agent::Claude,
        branch: None,
        ticket: None,
        started_at: at(16, 10),
        ended_at: at(16, 11),
        spans: None,
    }
}

fn ids(items: &[WorkItem]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

#[test]
fn classifies_branches_and_commit_subjects() {
    let cases: [(Option<&str>, &[&str], WorkType); 16] = [
        (Some("fix/18550"), &[], WorkType::Bug),
        (Some("bugfix/login"), &[], WorkType::Bug),
        (Some("hotfix/a"), &[], WorkType::Bug),
        (Some("bug/a"), &[], WorkType::Bug),
        (Some("feature/26412-stock"), &[], WorkType::Feature),
        (Some("feat/a"), &[], WorkType::Feature),
        (Some("main"), &["fix: crash"], WorkType::Bug),
        (Some("main"), &["fix(ui): crash"], WorkType::Bug),
        (Some("main"), &["feat: chart"], WorkType::Feature),
        (Some("main"), &["feat(ui): chart"], WorkType::Feature),
        (Some("feature/a"), &["fix: crash"], WorkType::Bug),
        (Some("fix/a"), &["feat: chart"], WorkType::Bug),
        (
            Some("main"),
            &["feat: chart", "fix(ui): crash"],
            WorkType::Bug,
        ),
        (Some("main"), &["docs: guide"], WorkType::Other),
        (Some("main"), &[], WorkType::Conversation),
        (Some("prefix/fix/a"), &["prefix fix: nope"], WorkType::Other),
    ];
    for (branch, commits, expected) in cases {
        assert_eq!(
            classify_work(branch, commits),
            expected,
            "{branch:?} {commits:?}"
        );
    }
    assert_eq!(
        classify_work(Some("featureless"), &[]),
        WorkType::Conversation
    );
    assert_eq!(classify_work(None, &[]), WorkType::Conversation);
}

#[test]
fn extracts_a_ticket_from_the_branch() {
    let cases = [
        ("fix/18550", Some("#18550")),
        ("feature/26412-service-stock", Some("#26412")),
        ("feat/ABC-123-name", Some("#123")),
        ("main", None),
        ("feature/v2", None),
    ];
    for (branch, expected) in cases {
        assert_eq!(
            ticket_from_branch(Some(branch)).as_deref(),
            expected,
            "{branch}"
        );
    }
    assert_eq!(ticket_from_branch(None), None);
}

#[test]
fn today_runs_from_midnight_to_the_next_midnight() {
    let window = work_window(WorkPeriod::Today, now());
    assert_eq!((window.start, window.end), (at(16, 0), at(17, 0)));
}

#[test]
fn weeks_start_on_monday_including_when_today_is_sunday() {
    let window = work_window(WorkPeriod::Week, now());
    assert_eq!((window.start, window.end), (at(12, 0), at(19, 0)));
    let sunday = work_window(WorkPeriod::Week, at(18, 12));
    assert_eq!((sunday.start, sunday.end), (at(12, 0), at(19, 0)));
}

#[test]
fn months_and_years_roll_over() {
    let december = Local
        .with_ymd_and_hms(2026, 12, 31, 12, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    let window = work_window(WorkPeriod::Month, december);
    let first = Local
        .with_ymd_and_hms(2026, 12, 1, 0, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    let next = Local
        .with_ymd_and_hms(2027, 1, 1, 0, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    assert_eq!((window.start, window.end), (first, next));
    let new_year = Local
        .with_ymd_and_hms(2027, 1, 1, 12, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    let monday = Local
        .with_ymd_and_hms(2026, 12, 28, 0, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    assert_eq!(work_window(WorkPeriod::Week, new_year).start, monday);
}

#[test]
fn leap_february_has_twenty_nine_days() {
    let leap = Local
        .with_ymd_and_hms(2028, 2, 29, 12, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    let window = work_window(WorkPeriod::Month, leap);
    let start = Local
        .with_ymd_and_hms(2028, 2, 1, 0, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    let end = Local
        .with_ymd_and_hms(2028, 3, 1, 0, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    assert_eq!((window.start, window.end), (start, end));
}

#[test]
fn a_day_is_about_twenty_four_hours_across_daylight_saving() {
    let window = work_window(WorkPeriod::Today, at(8, 12));
    let hours = (window.end - window.start) / 3_600_000;
    assert!((23..=25).contains(&hours), "{hours}");
}

#[test]
fn counts_each_item_once_on_its_last_activity_day() {
    let mut one = item("one");
    one.started_at = at(15, 10);
    one.ended_at = at(16, 9);
    let mut two = item("two");
    two.kind = WorkType::Bug;
    two.project_id = "b".to_string();
    two.project = "Beta".to_string();
    let mut three = item("three");
    three.kind = WorkType::Other;
    let mut four = item("four");
    four.kind = WorkType::Conversation;
    let mut old = item("old");
    old.ended_at = at(15, 10);
    let mut future = item("future");
    future.ended_at = at(17, 0);
    let report = aggregate_work(
        &[one, two, three, four, old, future],
        WorkPeriod::Today,
        now(),
        now(),
    );
    assert_eq!(report.total, 4);
    assert_eq!(report.counts.feature, 1);
    assert_eq!(report.counts.bug, 1);
    assert_eq!(report.counts.other, 1);
    assert_eq!(report.counts.conversation, 1);
    let projects: Vec<(&str, usize, i64)> = report
        .projects
        .iter()
        .map(|row| (row.project.as_str(), row.total, row.duration_ms))
        .collect();
    assert_eq!(
        projects,
        vec![("Alpha", 3, 39_600_000), ("Beta", 1, 3_600_000)]
    );
    assert_eq!(ids(&report.items), vec!["two", "three", "four", "one"]);
    assert_eq!(report.buckets[0].counts, report.counts);
}

#[test]
fn zero_fills_days_and_leaves_the_input_alone() {
    let items = vec![{
        let mut only = item("one");
        only.ended_at = at(16, 9);
        only
    }];
    let report = aggregate_work(&items, WorkPeriod::Week, now(), now());
    assert_eq!(report.buckets.len(), 7);
    assert_eq!(report.buckets[0].key, "2026-10-12");
    assert_eq!(report.buckets[0].total, 0);
    assert_eq!(report.projects[0].duration_ms, 0);
    assert_eq!(
        aggregate_work(&[], WorkPeriod::Month, now(), now())
            .buckets
            .len(),
        31
    );
    assert_eq!(
        aggregate_work(&[], WorkPeriod::Today, now(), now()).total,
        0
    );
}

#[test]
fn active_time_counts_only_the_spans_inside_the_period() {
    let min = 60_000;
    let spans = vec![(0, 10 * min), (70 * min, 74 * min)];
    let session = WorkItem {
        started_at: 0,
        ended_at: 74 * min,
        spans: Some(spans),
        ..item("s")
    };
    assert_eq!(active_ms(&session, 0, 100 * min), 14 * min);
    assert_eq!(active_ms(&session, 72 * min, 100 * min), 2 * min);
}

#[test]
fn an_item_without_spans_counts_its_whole_span() {
    let session = WorkItem {
        started_at: 0,
        ended_at: 5 * 60_000,
        spans: Some(Vec::new()),
        ..item("s")
    };
    assert_eq!(active_ms(&session, 0, 100 * 60_000), 5 * 60_000);
}

#[test]
fn steps_the_anchor_back_a_day_a_week_or_a_month_and_never_past_now() {
    let yesterday = shift_anchor(WorkPeriod::Today, now(), -1);
    let window = work_window(WorkPeriod::Today, yesterday);
    assert_eq!((window.start, window.end), (at(15, 0), at(16, 0)));
    assert_eq!(
        work_window(WorkPeriod::Week, shift_anchor(WorkPeriod::Week, now(), -1)).start,
        at(5, 0)
    );
    let late_month = Local
        .with_ymd_and_hms(2026, 10, 31, 12, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    let previous = work_window(
        WorkPeriod::Month,
        shift_anchor(WorkPeriod::Month, late_month, -1),
    );
    let september = Local
        .with_ymd_and_hms(2026, 9, 1, 0, 0, 0)
        .earliest()
        .expect("local")
        .timestamp_millis();
    assert_eq!(previous.start, september);
    assert_eq!(shift_anchor(WorkPeriod::Today, now(), 3), now());
}

#[test]
fn a_past_period_counts_up_to_its_own_end() {
    let mut yesterday = item("yesterday");
    yesterday.ended_at = at(15, 23);
    let today = item("today");
    let items = vec![yesterday, today];
    let past = aggregate_work(&items, WorkPeriod::Today, now(), at(15, 12));
    assert_eq!(ids(&past.items), vec!["yesterday"]);
    assert_eq!((past.start, past.end), (at(15, 0), at(16, 0)));
    assert_eq!(
        ids(&aggregate_work(&items, WorkPeriod::Today, now(), now()).items),
        vec!["today"]
    );
}
