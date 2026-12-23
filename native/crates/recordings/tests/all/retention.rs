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

#[test]
fn protected_recordings_are_never_selected() {
    let entries = [entry("live", 40, 80), entry("a", 5, 60), entry("b", 1, 60)];
    let protected: HashSet<String> = ["live".to_string()].into_iter().collect();
    assert_eq!(
        select_retention(&entries, NOW, 14, 100 * MB, &protected),
        vec!["a", "b"]
    );
}
