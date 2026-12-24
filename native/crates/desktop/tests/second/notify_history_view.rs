use dawsha_core::ids::SessionId;
use dawsha_desktop::notify::{append_history, needs_entry};
use dawsha_desktop::notify_history::{
    clear, mark_read, rows, sections, unread_count, visible, HistoryRow, NotesFilter, Section,
};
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
fn clear_empties_the_saved_list_only_when_called() {
    let folder = temp_folder("clear");
    add(&folder, "A", Some("Smoke"), 1);
    assert_eq!(rows(&folder).len(), 1);
    clear(&folder).expect("clear");
    assert!(rows(&folder).is_empty());
    assert!(folder.join("notification-history.json").exists());
}

#[test]
fn the_list_leads_with_what_waits_then_splits_by_day_and_counts_repeats() {
    let row = |id: i64, message: &str, source: &str, at: i64| HistoryRow {
        id,
        message: message.to_string(),
        kind: "info".to_string(),
        source: source.to_string(),
        at,
        read: true,
        group: None,
        pane_id: None,
        view: None,
    };
    let all = [
        row(5, "Build needs you", "needs", 30),
        row(4, "Closed PR", "app", 30),
        row(3, "Closed PR", "app", 30),
        row(2, "Limit at 80%", "limit", 20),
        row(1, "Closed PR", "app", 10),
    ];
    let shown: Vec<&HistoryRow> = all.iter().collect();
    let listed = sections(&shown, &HashSet::from([5, 3]), 3, |at| at / 10);
    type Line = (i64, usize, bool);
    let brief: Vec<(Section, Vec<Line>)> = listed
        .into_iter()
        .map(|(section, entries)| {
            let entries = entries.iter().map(|e| (e.row.id, e.times, e.unread));
            (section, entries.collect())
        })
        .collect();
    assert_eq!(
        brief,
        [
            (Section::NeedsYou, vec![(5, 1, true)]),
            (Section::Today, vec![(4, 2, true)]),
            (Section::Yesterday, vec![(2, 1, false)]),
            (Section::Earlier, vec![(1, 1, false)]),
        ]
    );
}
