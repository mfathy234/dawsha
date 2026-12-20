//! Ported from tests/unit/workCollector.test.ts (WorkService): snapshot reuse, exact spans per period, missing transcripts and the recap changes.

use chrono::{Local, TimeZone};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::WorkPeriod;
use dawsha_recap::work_items::WorkSession;
use dawsha_recap::work_recap::RecapChange;
use dawsha_recap::work_service::WorkService;
use dawsha_recap::work_worktrees::WorkProject;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const MINUTE: i64 = 60_000;

fn at_hour(hour: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, 16, hour, 0, 0)
        .earliest()
        .expect("a local time that exists")
        .timestamp_millis()
}

fn projects() -> Vec<WorkProject> {
    vec![WorkProject {
        id: "p".to_string(),
        name: "Project".to_string(),
        folder: "C:/project".to_string(),
    }]
}

fn session(id: &str, started_at: i64, last_activity_at: i64) -> WorkSession {
    WorkSession {
        agent: Agent::Claude,
        id: id.to_string(),
        project_id: "p".to_string(),
        title: "Stock service".to_string(),
        started_at,
        modified_at: 9000,
        last_activity_at: Some(last_activity_at),
        work_branch: Some("feature/26412-stock".to_string()),
        active_spans: None,
        source_path: None,
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-work-service-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

fn records(start: i64, minutes: &[i64]) -> String {
    minutes
        .iter()
        .map(|m| {
            let at = chrono::DateTime::from_timestamp_millis(start + m * MINUTE)
                .expect("a valid time")
                .to_rfc3339();
            format!(r#"{{"timestamp":"{at}"}}"#)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn coalesces_a_scan_and_reuses_the_snapshot_across_periods_without_scanning_on_construction() {
    let scans = Arc::new(AtomicUsize::new(0));
    let counter = scans.clone();
    let service = WorkService::new(move |_, _| {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(Vec::new())
    });
    let now = at_hour(12);
    assert_eq!(scans.load(Ordering::SeqCst), 0);
    let first = service
        .report_at(now, WorkPeriod::Today, &projects(), 0)
        .expect("a report");
    let second = service
        .report_at(now, WorkPeriod::Today, &projects(), 0)
        .expect("a report");
    assert_eq!(scans.load(Ordering::SeqCst), 1);
    assert_eq!(first, second);
    service
        .report_at(now, WorkPeriod::Week, &projects(), 0)
        .expect("a report");
    assert_eq!(scans.load(Ordering::SeqCst), 1);
}

#[test]
fn reads_exact_spans_only_for_the_requested_period_and_notices_transcript_changes_on_refresh() {
    let now = at_hour(12);
    let start = now - 20 * MINUTE;
    let dir = scratch("exact");
    let path = dir.join("session.jsonl");
    fs::write(&path, records(start, &[0, 4, 8, 12])).expect("the transcript");
    let mut active = session("a", start, now - MINUTE);
    active.active_spans = Some(vec![(start, start + MINUTE)]);
    active.source_path = Some(path.clone());
    let mut old = session("old", 1000, 2000);
    old.source_path = Some(dir.join("missing.jsonl"));
    let service = WorkService::new(move |_, _| Ok(vec![active.clone(), old.clone()]));

    let first = service
        .report_at(now, WorkPeriod::Today, &projects(), 0)
        .expect("a report");
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.projects[0].duration_ms, 12 * MINUTE);

    fs::write(&path, records(start, &[0, 4, 8, 12, 16])).expect("the grown transcript");
    let refreshed = service
        .report_at(now, WorkPeriod::Today, &projects(), 0)
        .expect("a report");
    assert_eq!(refreshed.projects[0].duration_ms, 16 * MINUTE);
}

#[test]
fn keeps_readable_work_visible_when_another_indexed_transcript_is_deleted_or_inaccessible() {
    let now = at_hour(12);
    let start = now - 10 * MINUTE;
    let dir = scratch("missing");
    let path = dir.join("session.jsonl");
    fs::write(&path, records(start, &[0])).expect("the transcript");
    let mut readable = session("a", start, now - 1000);
    readable.source_path = Some(path);
    let mut missing = session("missing", start, now - 1000);
    missing.source_path = Some(dir.join("missing.jsonl"));
    let service = WorkService::new(move |_, _| Ok(vec![readable.clone(), missing.clone()]));

    let report = service
        .report_at(now, WorkPeriod::Today, &projects(), 0)
        .expect("a report");
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.projects[0].duration_ms, MINUTE);
}

#[test]
fn reads_the_changes_of_each_session_in_todays_report_for_the_recap() {
    let now = at_hour(12);
    let start = now - 10 * MINUTE;
    let service = WorkService::new(move |_, _| Ok(vec![session("a", start, now - 1000)]));
    let seen = Mutex::new(Vec::new());
    let recap = service
        .recap_at(now, &projects(), |folder, branch, _, _| {
            seen.lock()
                .expect("the seen list")
                .push(format!("{folder}|{}", branch.unwrap_or("none")));
            RecapChange {
                files: 2,
                added: 7,
                removed: 1,
                commits: None,
            }
        })
        .expect("a recap");
    assert_eq!(recap.report.items.len(), 1);
    let expected = RecapChange {
        files: 2,
        added: 7,
        removed: 1,
        commits: None,
    };
    assert_eq!(recap.changes.values().collect::<Vec<_>>(), vec![&expected]);
    assert_eq!(
        seen.lock().expect("the seen list").as_slice(),
        ["C:/project|feature/26412-stock"]
    );
}

#[test]
fn a_failed_scan_is_reported_and_retried_on_the_next_request() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let service = WorkService::new(move |_, _| {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            Err("The session index is busy.".to_string())
        } else {
            Ok(Vec::new())
        }
    });
    let now = at_hour(12);
    assert_eq!(
        service.report_at(now, WorkPeriod::Today, &projects(), 0),
        Err("The session index is busy.".to_string())
    );
    assert!(service
        .report_at(now, WorkPeriod::Today, &projects(), 0)
        .is_ok());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
