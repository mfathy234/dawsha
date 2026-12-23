use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::clips::{NotesMsg, NotesState};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::notify::{append_history, needs_entry};
use dawsha_desktop::notify_history::{
    clear, clear_summary, groups, mark_read, rows, sources_present, unread_count, visible,
    HistoryRow, NotesFilter,
};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::ui::dialog::{confirm_label, Verb};
use dawsha_supervisor::pane_env::Launch;
use std::collections::HashSet;
use std::path::PathBuf;

fn temp_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-notify-view-test-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn add(folder: &std::path::Path, title: &str, project: Option<&str>, at: i64) {
    append_history(folder, |id| {
        needs_entry(id, title, project, SessionId(1), at)
    })
    .expect("append");
}

#[test]
fn the_saved_history_is_read_newest_first_with_its_groups() {
    let folder = temp_folder("read");
    add(&folder, "Build", Some("Smoke"), 100);
    add(&folder, "Review", None, 300);
    add(&folder, "Deploy", Some("Smoke"), 200);
    let all = rows(&folder);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].message, "Review needs you");
    assert_eq!(all[0].group_name(), "General");
    assert_eq!(all[1].group_name(), "Smoke");
    assert_eq!(unread_count(&all), 3);
}

#[test]
fn unread_only_hides_the_entries_that_were_not_fresh_on_opening() {
    let folder = temp_folder("unread");
    add(&folder, "A", Some("Smoke"), 1);
    let mut all = rows(&folder);
    all[0].read = true;
    assert_eq!(unread_count(&all), 0);
    let fresh = HashSet::new();
    let unread_only = NotesFilter {
        source: None,
        unread_only: true,
    };
    assert!(visible(&all, &unread_only, &fresh).is_empty());
    assert_eq!(visible(&all, &NotesFilter::default(), &fresh).len(), 1);
}

#[test]
fn opening_the_list_marks_the_saved_entries_read_and_keeps_the_fresh_ones_for_the_unread_tab() {
    let folder = temp_folder("mark-read");
    add(&folder, "A", Some("Smoke"), 1);
    add(&folder, "B", None, 2);
    let before = rows(&folder);
    let fresh: HashSet<i64> = before
        .iter()
        .filter(|row| !row.read)
        .map(|row| row.id)
        .collect();
    assert_eq!(fresh.len(), 2);
    mark_read(&folder).expect("mark read");
    let after = rows(&folder);
    assert_eq!(unread_count(&after), 0);
    let unread_only = NotesFilter {
        source: None,
        unread_only: true,
    };
    assert_eq!(visible(&after, &unread_only, &fresh).len(), 2);
    assert!(visible(&after, &unread_only, &HashSet::new()).is_empty());
}

#[test]
fn the_source_filter_lists_only_the_sources_present_in_electron_order() {
    let folder = temp_folder("sources");
    add(&folder, "A", Some("Smoke"), 1);
    append_history(&folder, |id| {
        serde_json::json!({"id": id, "message": "PR ready", "kind": "info", "source": "pr", "at": 5, "read": false})
    })
    .expect("append");
    append_history(&folder, |id| {
        serde_json::json!({"id": id, "message": "Odd", "kind": "info", "source": "mystery", "at": 6, "read": false})
    })
    .expect("append");
    let all = rows(&folder);
    assert_eq!(sources_present(&all), vec!["needs", "pr", "app"]);
    let pr = NotesFilter {
        source: Some("pr".into()),
        unread_only: false,
    };
    let shown = visible(&all, &pr, &HashSet::new());
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].message, "PR ready");
    let app = NotesFilter {
        source: Some("app".into()),
        unread_only: false,
    };
    assert_eq!(visible(&all, &app, &HashSet::new())[0].message, "Odd");
}

#[test]
fn a_notice_about_a_pane_keeps_the_session_it_belongs_to() {
    let folder = temp_folder("pane-target");
    add(&folder, "Build", Some("Smoke"), 1);
    let all = rows(&folder);
    assert_eq!(all[0].pane_id.as_deref(), Some("1"));
}

fn window_with_sessions(ids: &[u64]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for id in ids {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(*id),
                command: "powershell.exe".into(),
            },
        );
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session: SessionId(*id),
                generation: 1,
                seq: 0,
                cols: 20,
                rows: 4,
                lines: vec![String::new(); 4],
                styles: vec![],
                cursor: Cursor { row: 0, col: 0 },
            }),
        );
    }
    app.unsent.clear();
    app
}

fn notice(pane: Option<&str>) -> HistoryRow {
    HistoryRow {
        id: 1,
        message: "Build needs you".into(),
        kind: "needs".into(),
        source: "needs".into(),
        at: 1,
        read: true,
        group: None,
        pane_id: pane.map(str::to_string),
        view: None,
    }
}

#[test]
fn clicking_a_notice_focuses_its_session_only_while_that_session_is_open() {
    let mut app = window_with_sessions(&[1, 7]);
    app.focused = 0;
    app.panes[1].launch = Some(Launch {
        pid: 1,
        started_at: 100,
        cwd: String::new(),
    });
    let row = |id: i64, pane: &str, at: i64| HistoryRow {
        id,
        at,
        ..notice(Some(pane))
    };
    app.notes = NotesState {
        open: true,
        rows: vec![row(1, "9", 150), row(2, "7", 50), row(3, "7", 150)],
        ..NotesState::default()
    };
    let _ = update(&mut app, Msg::Notes(NotesMsg::Jump(1)));
    assert_eq!(app.focused, 0, "a closed session is not focused");
    let _ = update(&mut app, Msg::Notes(NotesMsg::Jump(2)));
    assert_eq!(
        app.focused, 0,
        "a notice older than the session belongs to an earlier one with the same number"
    );
    assert!(app.notes.open);
    let _ = update(&mut app, Msg::Notes(NotesMsg::Jump(3)));
    assert_eq!(app.focused, 1);
    assert!(!app.notes.open, "the list closes on the jump");
}

#[test]
fn groups_keep_the_order_they_first_appear_in() {
    let folder = temp_folder("groups");
    add(&folder, "Old", None, 1);
    add(&folder, "New", Some("Smoke"), 9);
    add(&folder, "Newer", None, 10);
    let all = rows(&folder);
    let refs = visible(&all, &NotesFilter::default(), &HashSet::new());
    let grouped = groups(&refs);
    let names: Vec<&str> = grouped.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, vec!["General", "Smoke"]);
    assert_eq!(grouped[0].1.len(), 2);
    assert_eq!(grouped[0].1[0].message, "Newer needs you");
}

#[test]
fn the_clear_summary_counts_each_group_when_there_are_several() {
    let folder = temp_folder("summary");
    add(&folder, "A", Some("Smoke"), 1);
    add(&folder, "B", Some("Smoke"), 2);
    assert_eq!(clear_summary(&rows(&folder)), "2 notifications");
    add(&folder, "C", None, 3);
    assert_eq!(
        clear_summary(&rows(&folder)),
        "3 notifications (General 1, Smoke 2)"
    );
    let label = confirm_label(Verb::Clear, &clear_summary(&rows(&folder)));
    assert!(label.starts_with("Clear “3 notif") && label.contains('…'));
}

#[test]
fn clear_empties_the_saved_list_only_when_called() {
    let folder = temp_folder("clear");
    add(&folder, "A", Some("Smoke"), 1);
    assert_eq!(rows(&folder).len(), 1);
    clear(&folder).expect("clear");
    assert!(rows(&folder).is_empty());
    assert!(folder.join("notification-history.json").exists());
}
