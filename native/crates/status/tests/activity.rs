use dawsha_status::activity::{
    ago, blame_lines, collect_edits, collect_process_activity, pane_activity_status,
    parse_posix_processes, select_process_activity, BlameSource, EditRecord, ProcessRecord,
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
fn parses_posix_rows_and_turns_elapsed_time_into_start_times() {
    let parsed = parse_posix_processes(
        "  100     1  00:12.50 2048 /bin/zsh\n  101   100  1-02:03:04 4096 node",
        1_000_000.0,
    );
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].pid, 100);
    assert_eq!(parsed[0].parent_pid, Some(1));
    assert_eq!(parsed[0].name, "/bin/zsh");
    assert_eq!(parsed[0].memory_bytes, 2048.0 * 1024.0);
    assert!(parsed[0].started_at.is_some_and(|at| at > 0.0));
    assert_eq!(parsed[1].name, "node");
    assert!(parsed[1].started_at.unwrap_or(f64::MAX) < parsed[0].started_at.unwrap_or(0.0));
}

#[test]
fn skips_posix_rows_with_impossible_elapsed_time() {
    let parsed = parse_posix_processes("  100 1 00:75 10 zsh\n  101 1 garbage 10 zsh", 1000.0);
    assert!(parsed.is_empty());
}

#[test]
fn keeps_non_ascii_process_names_whole() {
    let parsed = parse_posix_processes("  7 1 00:01 10 مشروع.exe", 1000.0);
    assert_eq!(parsed[0].name, "مشروع.exe");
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

#[test]
fn treats_a_failed_process_read_as_no_activity() {
    let roots = [root("tab-a", 100, 1000.0)];
    assert!(collect_process_activity(&roots, || Err("Access denied".to_owned())).is_empty());
    assert!(collect_process_activity(&[], || Ok(records())).is_empty());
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
fn puts_the_project_prefix_back_on_paths() {
    let events = [edit(2.0, "C:/proj/src/a.ts", 1, 0)];
    assert!(collect_edits(&events, "C:/proj", "pkg").contains_key("pkg/src/a.ts"));
}

#[test]
fn matches_arabic_project_folders_and_windows_paths() {
    let events = [edit(2.0, "C:\\مشروع\\src\\a.ts", 1, 0)];
    assert!(collect_edits(&events, "C:\\مشروع", "").contains_key("src/a.ts"));
}

fn session(key: &str, label: &str, edits: Vec<EditRecord>) -> BlameSource {
    BlameSource {
        key: key.to_owned(),
        label: label.to_owned(),
        agent: None,
        edits,
    }
}

fn change(at: f64, added: u32, task: &str) -> EditRecord {
    EditRecord {
        at,
        added,
        removed: 0,
        task: task.to_owned(),
    }
}

#[test]
fn gives_one_session_every_added_line_with_its_latest_task() {
    let mut auth = session("a", "Auth session", vec![change(10.0, 2, "login")]);
    auth.edits.push(EditRecord {
        at: 30.0,
        added: 0,
        removed: 1,
        task: "later".to_owned(),
    });
    let map = blame_lines(&[3, 4, 9], &[auth]);
    assert_eq!(map.keys().copied().collect::<Vec<_>>(), vec![3, 4, 9]);
    let nine = map.get(&9).expect("line 9");
    assert_eq!(
        (nine.label.as_str(), nine.task.as_str(), nine.at),
        ("Auth session", "later", 30.0)
    );
}

#[test]
fn hands_lines_out_in_file_order_to_edits_in_time_order() {
    let auth = session("a", "Auth session", vec![change(10.0, 2, "login")]);
    let docs = session("b", "Docs session", vec![change(20.0, 1, "docs")]);
    let map = blame_lines(&[7, 1, 2], &[docs, auth]);
    assert_eq!(map.get(&1).map(|b| b.label.as_str()), Some("Auth session"));
    assert_eq!(map.get(&2).map(|b| b.label.as_str()), Some("Auth session"));
    assert_eq!(map.get(&7).map(|b| b.label.as_str()), Some("Docs session"));
}

#[test]
fn carries_the_agent_kind_for_the_gutter_mark() {
    let mut auth = session("a", "Auth session", vec![change(10.0, 1, "login")]);
    auth.agent = Some("codex".to_owned());
    assert_eq!(
        blame_lines(&[3], &[auth])
            .get(&3)
            .and_then(|b| b.agent.clone())
            .as_deref(),
        Some("codex")
    );
}

#[test]
fn leaves_lines_nothing_accounts_for_unmarked() {
    let auth = session("a", "Auth session", vec![change(10.0, 2, "login")]);
    let docs = session("b", "Docs session", vec![change(20.0, 1, "docs")]);
    assert!(!blame_lines(&[1, 2, 3, 4], &[auth, docs]).contains_key(&4));
}

#[test]
fn shows_nothing_without_data() {
    let auth = session("a", "Auth session", vec![change(10.0, 2, "login")]);
    let gone = session("b", "Docs session", vec![change(1.0, 0, "")]);
    assert!(blame_lines(&[1], &[]).is_empty());
    assert!(blame_lines(&[], std::slice::from_ref(&auth)).is_empty());
    assert_eq!(blame_lines(&[1, 2], &[auth, gone]).len(), 2);
}

#[test]
fn uses_the_age_words_a_list_needs() {
    let now = 10.0 * 86_400_000.0;
    assert_eq!(ago(now - 10_000.0, now), "just now");
    assert_eq!(ago(now - 5.0 * 60_000.0, now), "5m ago");
    assert_eq!(ago(now - 3.0 * 3_600_000.0, now), "3h ago");
    assert_eq!(ago(now - 4.0 * 86_400_000.0, now), "4d ago");
}

#[test]
fn tab_is_busy_only_while_the_agent_is_working() {
    assert_eq!(
        pane_activity_status(false, true, Some(ObservedStatus::Idle)),
        ObservedStatus::Busy
    );
    assert_eq!(
        pane_activity_status(false, false, Some(ObservedStatus::Busy)),
        ObservedStatus::Busy
    );
    assert_eq!(
        pane_activity_status(false, false, None),
        ObservedStatus::Idle
    );
    assert_eq!(
        pane_activity_status(false, false, Some(ObservedStatus::Idle)),
        ObservedStatus::Idle
    );
}

#[test]
fn exited_tab_stays_exited_even_when_a_stale_signal_says_working() {
    assert_eq!(
        pane_activity_status(true, true, Some(ObservedStatus::Busy)),
        ObservedStatus::Exited
    );
}
