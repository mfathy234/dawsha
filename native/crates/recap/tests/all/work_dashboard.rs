//! Ported from tests/unit/workDashboard.test.ts: classification, calendar periods, aggregation, active time, tickets and stepping.

use chrono::{Local, TimeZone};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{aggregate_work, WorkItem, WorkPeriod, WorkType};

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
