//! Terminal process activity: parsing, root selection, descendants and denied enumeration (processActivity.test.ts).

use dawsha_services::error::ServiceError;
use dawsha_services::process_activity::{
    collect_process_activity, parse_posix_processes, select_process_activity, ProcessRecord,
    ProcessRoot,
};

fn record(pid: u32, parent: Option<u32>, name: &str, started: i64, memory: f64) -> ProcessRecord {
    ProcessRecord {
        pid,
        parent_pid: parent,
        name: name.into(),
        started_at: Some(started),
        memory_bytes: memory,
    }
}

fn records() -> Vec<ProcessRecord> {
    vec![
        record(100, Some(1), "cmd.exe", 1000, 100.0),
        record(101, Some(100), "node.exe", 1100, 200.0),
        record(102, Some(101), "helper.exe", 1200, 300.0),
        record(300, Some(1), "unrelated.exe", 1000, 10.0),
    ]
}

fn root(tab: &str, pid: u32, started: i64) -> ProcessRoot {
    ProcessRoot {
        tab_id: tab.into(),
        pid,
        started_at: started,
    }
}

#[test]
fn parses_macos_ps_rows_and_converts_elapsed_time_to_start_times() {
    let parsed = parse_posix_processes(
        "  100     1  00:12.50 2048 /bin/zsh\n  101   100  1-02:03:04 4096 node",
        1_000_000,
    );
    assert_eq!(parsed.len(), 2);
    assert_eq!(
        (parsed[0].pid, parsed[0].parent_pid, parsed[0].name.as_str()),
        (100, Some(1), "/bin/zsh")
    );
    let first = parsed[0].started_at.expect("start");
    let second = parsed[1].started_at.expect("start");
    assert!(first > 0);
    assert!(second < first);
    assert_eq!(
        (parsed[1].pid, parsed[1].parent_pid, parsed[1].name.as_str()),
        (101, Some(100), "node")
    );
}

#[test]
fn returns_only_a_terminal_root_and_descendants_tagged_to_its_tab() {
    let found = select_process_activity(&[root("tab-a", 100, 1000)], &records());
    let shown: Vec<(String, u32, String)> = found
        .iter()
        .map(|p| (p.tab_id.clone(), p.pid, p.name.clone()))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("tab-a".to_string(), 100, "cmd.exe".to_string()),
            ("tab-a".to_string(), 101, "node.exe".to_string()),
            ("tab-a".to_string(), 102, "helper.exe".to_string()),
        ]
    );
}

#[test]
fn rejects_missing_or_reused_root_pids_and_children_older_than_their_parent() {
    assert!(select_process_activity(&[root("missing", 999, 1000)], &records()).is_empty());
    assert!(select_process_activity(&[root("reused", 100, 100_000)], &records()).is_empty());
    let mut with_stale = records();
    with_stale.push(record(103, Some(100), "old.exe", 500, 10.0));
    assert!(
        !select_process_activity(&[root("tab-a", 100, 1000)], &with_stale)
            .iter()
            .any(|p| p.pid == 103)
    );
}

#[test]
fn treats_denied_process_enumeration_as_unavailable_without_throwing() {
    let result = collect_process_activity(&[root("tab-a", 100, 1000)], || {
        Err(ServiceError::new("Access denied"))
    });
    assert!(result.is_empty());
}
