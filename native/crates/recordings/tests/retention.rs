use dawsha_recordings::format::DAY_MS;
use dawsha_recordings::retention::{select_retention, RetentionEntry};
use std::collections::HashSet;

const NOW: i64 = 100 * DAY_MS;
const MB: u64 = 1024 * 1024;

fn entry(id: &str, days_old: i64, megabytes: u64) -> RetentionEntry {
    RetentionEntry {
        id: id.into(),
        bytes: megabytes * MB,
        updated_at: NOW - days_old * DAY_MS,
    }
}

fn none() -> HashSet<String> {
    HashSet::new()
}

#[test]
fn keeps_recent_small_recordings() {
    let entries = [entry("a", 1, 5), entry("b", 2, 5)];
    assert!(select_retention(&entries, NOW, 14, 100 * MB, &none()).is_empty());
}

#[test]
fn deletes_recordings_past_the_keep_window_oldest_first() {
    let entries = [
        entry("new", 1, 1),
        entry("old", 20, 1),
        entry("older", 40, 1),
    ];
    assert_eq!(
        select_retention(&entries, NOW, 14, 100 * MB, &none()),
        vec!["older", "old"]
    );
}

#[test]
fn deletes_the_oldest_remaining_until_the_total_fits_the_cap() {
    let entries = [
        entry("a", 5, 40),
        entry("b", 4, 40),
        entry("c", 3, 40),
        entry("d", 2, 40),
    ];
    assert_eq!(
        select_retention(&entries, NOW, 14, 100 * MB, &none()),
        vec!["a", "b"]
    );
}

#[test]
fn recordings_already_removed_by_age_do_not_count_toward_the_cap() {
    let entries = [entry("stale", 30, 90), entry("a", 2, 60), entry("b", 1, 30)];
    assert_eq!(
        select_retention(&entries, NOW, 14, 100 * MB, &none()),
        vec!["stale"]
    );
}

#[test]
fn protected_recordings_are_never_selected() {
    let entries = [entry("live", 40, 80), entry("a", 5, 60), entry("b", 1, 60)];
    let protected: HashSet<String> = ["live".to_string()].into_iter().collect();
    assert_eq!(
        select_retention(&entries, NOW, 14, 100 * MB, &protected),
        vec!["a", "b"]
    );
}

#[test]
fn ties_break_by_id_so_the_result_is_stable() {
    let entries = [entry("b", 3, 60), entry("a", 3, 60)];
    assert_eq!(
        select_retention(&entries, NOW, 14, 70 * MB, &none()),
        vec!["a"]
    );
}

#[test]
fn an_empty_list_selects_nothing() {
    assert!(select_retention(&[], NOW, 1, 0, &none()).is_empty());
}
