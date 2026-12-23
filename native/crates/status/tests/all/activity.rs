use dawsha_status::activity::{
    collect_edits, pane_activity_status, select_process_activity, EditRecord, ProcessRecord,
    ProcessRoot, TimelineEvent,
};
use dawsha_status::ObservedStatus;

fn record(pid: u32, parent: Option<u32>, name: &str, started: f64, memory: f64) -> ProcessRecord {
    ProcessRecord {
        pid,
        parent_pid: parent,
        name: name.to_owned(),
        started_at: Some(started),
        memory_bytes: memory,
    }
}

fn records() -> Vec<ProcessRecord> {
    vec![
        record(100, Some(1), "cmd.exe", 1000.0, 100.0),
        record(101, Some(100), "node.exe", 1100.0, 200.0),
        record(102, Some(101), "helper.exe", 1200.0, 300.0),
        record(300, Some(1), "unrelated.exe", 1000.0, 10.0),
    ]
}

fn root(tab: &str, pid: u32, started: f64) -> ProcessRoot {
    ProcessRoot {
        tab_id: tab.to_owned(),
        pid,
        started_at: started,
    }
}

#[test]
fn returns_only_a_pty_root_and_its_descendants_tagged_to_its_tab() {
    let found = select_process_activity(&[root("tab-a", 100, 1000.0)], &records());
    let shown: Vec<(&str, u32, &str)> = found
        .iter()
        .map(|p| (p.tab_id.as_str(), p.pid, p.name.as_str()))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("tab-a", 100, "cmd.exe"),
            ("tab-a", 101, "node.exe"),
            ("tab-a", 102, "helper.exe")
        ]
    );
}

#[test]
fn rejects_missing_or_reused_root_pids_and_children_older_than_their_parent() {
    assert!(select_process_activity(&[root("missing", 999, 1000.0)], &records()).is_empty());
    assert!(select_process_activity(&[root("reused", 100, 100_000.0)], &records()).is_empty());
    let mut with_stale = records();
    with_stale.push(record(103, Some(100), "old.exe", 500.0, 10.0));
    assert!(
        !select_process_activity(&[root("tab-a", 100, 1000.0)], &with_stale)
            .iter()
            .any(|p| p.pid == 103)
    );
}

fn edit(at: f64, path: &str, added: u32, removed: u32) -> TimelineEvent {
    TimelineEvent::Edit {
        at,
        path: path.to_owned(),
        added,
        removed,
    }
}

fn prompt(at: f64, text: &str) -> TimelineEvent {
    TimelineEvent::Prompt {
        at,
        text: text.to_owned(),
    }
}

#[test]
fn collects_edits_by_repo_relative_path_with_the_prompt_in_force() {
    let events = [
        prompt(1.0, "Add the   search panel"),
        edit(2.0, "C:\\proj\\src\\a.ts", 5, 1),
        prompt(3.0, "Now fix tests"),
        edit(4.0, "C:/proj/src/a.ts", 2, 0),
        TimelineEvent::Other,
    ];
    let edits = collect_edits(&events, "C:\\proj", "");
    assert_eq!(
        edits.keys().cloned().collect::<Vec<_>>(),
        vec!["src/a.ts".to_owned()]
    );
    assert_eq!(
        edits.get("src/a.ts"),
        Some(&vec![
            EditRecord {
                at: 2.0,
                added: 5,
                removed: 1,
                task: "Add the search panel".to_owned()
            },
            EditRecord {
                at: 4.0,
                added: 2,
                removed: 0,
                task: "Now fix tests".to_owned()
            },
        ])
    );
}

#[test]
fn exited_tab_stays_exited_even_when_a_stale_signal_says_working() {
    assert_eq!(
        pane_activity_status(true, true, Some(ObservedStatus::Busy)),
        ObservedStatus::Exited
    );
}
