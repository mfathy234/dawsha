//! Ported from tests/unit/workCollector.test.ts (WorkService): snapshot reuse, exact spans per period, missing transcripts and the recap changes.

use chrono::{Local, TimeZone};
use dawsha_recap::work_dashboard::WorkPeriod;
use dawsha_recap::work_service::WorkService;
use dawsha_recap::work_worktrees::WorkProject;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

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
