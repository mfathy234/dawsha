use dawsha_core::ids::SessionId;
use dawsha_desktop::notify::{append_history, needs_entry};
use dawsha_desktop::notify_history::{clear, clear_summary, groups, rows, unread_count, visible};
use dawsha_desktop::ui::dialog::{confirm_label, Verb};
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
fn unread_only_hides_the_read_entries() {
    let folder = temp_folder("unread");
    add(&folder, "A", Some("Smoke"), 1);
    let mut all = rows(&folder);
    all[0].read = true;
    assert_eq!(unread_count(&all), 0);
    assert!(visible(&all, true).is_empty());
    assert_eq!(visible(&all, false).len(), 1);
}

#[test]
fn groups_keep_the_order_they_first_appear_in() {
    let folder = temp_folder("groups");
    add(&folder, "Old", None, 1);
    add(&folder, "New", Some("Smoke"), 9);
    add(&folder, "Newer", None, 10);
    let all = rows(&folder);
    let refs = visible(&all, false);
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
