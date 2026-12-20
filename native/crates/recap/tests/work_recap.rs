//! Ported from tests/unit/workRecap.test.ts: numstat totals, commit-level sums, today's recap rows and the standup line.

use chrono::{Local, TimeZone};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{aggregate_work, WorkItem, WorkPeriod, WorkType};
use dawsha_recap::work_recap::{
    build_today_recap, format_recap_text, parse_commit_numstat, parse_numstat, RecapChange,
    RecapCommit, WorkRecapData,
};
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

fn no_cost(_: &WorkItem) -> Option<f64> {
    None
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
fn numstat_counts_each_file_once_and_sums_lines_with_binaries_as_zero() {
    let text = "3\t1\tsrc/a.ts\n2\t0\tsrc/b.ts\n\n4\t4\tsrc/a.ts\n-\t-\tlogo.png\n";
    assert_eq!(parse_numstat(text), change(3, 9, 5));
}

#[test]
fn numstat_reads_nothing_from_empty_or_unrelated_output() {
    assert_eq!(parse_numstat(""), change(0, 0, 0));
    assert_eq!(parse_numstat("commit message only\n"), change(0, 0, 0));
}

#[test]
fn numstat_accepts_windows_line_endings() {
    assert_eq!(parse_numstat("3\t1\tsrc/a.ts\r\n"), change(1, 3, 1));
}

#[test]
fn numstat_keeps_arabic_and_spaced_paths() {
    let text = "1\t0\tمرحبا/ملف one.ts\n";
    assert_eq!(parse_numstat(text), change(1, 1, 0));
}

#[test]
fn commit_numstat_keeps_each_commit_and_the_same_totals() {
    let h1 = "a".repeat(40);
    let h2 = "b".repeat(40);
    let text =
        format!("{h1}\n\n3\t1\tsrc/a.ts\n2\t0\tsrc/b.ts\n{h2}\n\n4\t4\tsrc/a.ts\n-\t-\tlogo.png\n");
    let parsed = parse_commit_numstat(&text);
    assert_eq!((parsed.files, parsed.added, parsed.removed), (3, 9, 5));
    assert_eq!(
        parsed.commits,
        Some(vec![
            RecapCommit {
                hash: h1,
                paths: vec!["src/a.ts".into(), "src/b.ts".into()],
                added: 5,
                removed: 1,
            },
            RecapCommit {
                hash: h2,
                paths: vec!["src/a.ts".into(), "logo.png".into()],
                added: 4,
                removed: 4,
            },
        ])
    );
}

#[test]
fn a_commit_shared_by_two_sessions_counts_once_in_the_totals() {
    let shared = RecapCommit {
        hash: "c".repeat(40),
        paths: vec!["src/a.ts".into(), "src/b.ts".into()],
        added: 10,
        removed: 2,
    };
    let own = RecapCommit {
        hash: "d".repeat(40),
        paths: vec!["src/c.ts".into()],
        added: 3,
        removed: 1,
    };
    let first = RecapChange {
        files: 2,
        added: 10,
        removed: 2,
        commits: Some(vec![shared.clone()]),
    };
    let second = RecapChange {
        files: 3,
        added: 13,
        removed: 3,
        commits: Some(vec![shared, own]),
    };
    let recap = build_today_recap(
        Some(&data(
            vec![item("a", 0, 40), item("b", 20, 30)],
            vec![("a", first), ("b", second)],
        )),
        now(),
        no_cost,
    );
    let rows: Vec<(&str, usize, u64)> = recap
        .rows
        .iter()
        .map(|row| (row.id.as_str(), row.files, row.added))
        .collect();
    assert_eq!(rows, vec![("a", 2, 10), ("b", 3, 13)]);
    assert_eq!(
        (recap.total_files, recap.total_added, recap.total_removed),
        (3, 13, 3)
    );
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

#[test]
fn a_session_with_no_time_today_is_left_out_and_active_time_is_clipped_to_now() {
    let mut late = item("late", 0, 0);
    late.started_at = at(14, 30);
    late.ended_at = at(14, 59);
    late.spans = Some(vec![(at(14, 30), at(15, 30))]);
    let mut idle = item("idle", 100, 0);
    idle.ended_at = idle.started_at;
    let recap = build_today_recap(Some(&data(vec![late, idle], vec![])), now(), no_cost);
    let ids: Vec<&str> = recap.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, vec!["late"]);
    assert_eq!(recap.rows[0].active_ms, minutes(30));
    assert_eq!(recap.rows[0].files, 0);
    assert_eq!(recap.total_cost_usd, None);
}

#[test]
fn the_recap_is_empty_without_data() {
    let recap = build_today_recap(None, now(), no_cost);
    assert!(recap.rows.is_empty());
    assert_eq!(recap.total_ms, 0);
}

#[test]
fn the_standup_line_gives_time_files_and_a_total() {
    let mut docs = item("b", 60, 12);
    docs.title = "Wrote the docs".to_string();
    docs.project = "Dawsha".to_string();
    let recap = build_today_recap(
        Some(&data(
            vec![item("a", 0, 40), docs],
            vec![("a", change(3, 20, 4)), ("b", change(0, 0, 0))],
        )),
        now(),
        |entry| if entry.id == "a" { Some(1.2) } else { None },
    );
    assert_eq!(
        format_recap_text(&recap),
        "Today: Fixed the restore bug in Platforms (40m, 3 files), Wrote the docs in Dawsha (12m). Total 52m, 3 files, $1.20."
    );
}

#[test]
fn the_standup_line_uses_the_singular_and_says_when_there_is_nothing() {
    let one = build_today_recap(
        Some(&data(vec![item("a", 0, 5)], vec![("a", change(1, 1, 0))])),
        now(),
        no_cost,
    );
    assert_eq!(
        format_recap_text(&one),
        "Today: Fixed the restore bug in Platforms (5m, 1 file). Total 5m, 1 file."
    );
    assert_eq!(
        format_recap_text(&build_today_recap(None, now(), no_cost)),
        "Today: nothing yet."
    );
}
