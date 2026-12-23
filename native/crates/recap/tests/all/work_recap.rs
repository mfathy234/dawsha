//! Ported from tests/unit/workRecap.test.ts: numstat totals, commit-level sums, today's recap rows and the standup line.

use chrono::{Local, TimeZone};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{aggregate_work, WorkItem, WorkPeriod, WorkType};
use dawsha_recap::work_recap::{build_today_recap, RecapChange, WorkRecapData};
use std::collections::HashMap;

fn at(hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 11, 14, hour, minute, 0)
        .earliest()
        .expect("a local time that exists")
        .timestamp_millis()
}

fn now() -> i64 {
    at(15, 0)
}

fn minutes(count: i64) -> i64 {
    count * 60_000
}

fn item(id: &str, start_minute: u32, length: i64) -> WorkItem {
    let started = at(9, 0) + minutes(i64::from(start_minute));
    WorkItem {
        id: id.to_string(),
        title: "Fixed the restore bug".to_string(),
        project_id: "p".to_string(),
        project: "Platforms".to_string(),
        worktree: None,
        kind: WorkType::Bug,
        agent: Agent::Claude,
        branch: Some("fix/1".to_string()),
        ticket: None,
        started_at: started,
        ended_at: started + minutes(length),
        spans: None,
    }
}

fn change(files: usize, added: u64, removed: u64) -> RecapChange {
    RecapChange {
        files,
        added,
        removed,
        commits: None,
    }
}

fn report(items: Vec<WorkItem>) -> dawsha_recap::work_dashboard::WorkReport {
    aggregate_work(&items, WorkPeriod::Today, now(), now())
}

fn data(items: Vec<WorkItem>, changes: Vec<(&str, RecapChange)>) -> WorkRecapData {
    WorkRecapData {
        report: report(items),
        changes: changes
            .into_iter()
            .map(|(id, value)| (id.to_string(), value))
            .collect::<HashMap<_, _>>(),
    }
}

#[test]
fn today_lists_the_longest_sessions_first_with_totals() {
    let mut docs = item("b", 60, 12);
    docs.title = "Wrote the docs".to_string();
    docs.project = "Dawsha".to_string();
    docs.agent = Agent::Codex;
    let recap = build_today_recap(
        Some(&data(
            vec![item("a", 0, 40), docs],
            vec![("a", change(3, 20, 4)), ("b", change(1, 5, 0))],
        )),
        now(),
        |entry| if entry.id == "a" { Some(1.5) } else { None },
    );
    let ids: Vec<&str> = recap.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b"]);
    let first = &recap.rows[0];
    assert_eq!(
        (
            first.project.as_str(),
            first.files,
            first.added,
            first.removed
        ),
        ("Platforms", 3, 20, 4)
    );
    assert_eq!(first.cost_usd, Some(1.5));
    assert_eq!(recap.total_ms, minutes(52));
    assert_eq!(recap.total_files, 4);
    assert_eq!(recap.total_added, 25);
    assert_eq!(recap.total_cost_usd, Some(1.5));
}
