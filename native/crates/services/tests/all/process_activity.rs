//! Terminal process activity: parsing, root selection, descendants and denied enumeration (processActivity.test.ts).

use dawsha_services::process_activity::{select_process_activity, ProcessRecord, ProcessRoot};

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
