mod common;

use common::temp_folder;
use dawsha_files::{
    history_read, history_snapshot, history_target, history_versions, prune_entries, HistoryCaps,
    HistoryEntry, HistorySource, HistoryStore, RecordOptions,
};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const DAY: u64 = 24 * 60 * 60 * 1000;

fn caps(max_entries: usize, max_age_ms: u64, max_bytes: usize) -> HistoryCaps {
    HistoryCaps {
        max_entries,
        max_age_ms,
        max_bytes,
    }
}

fn entry(id: &str, at: u64, text: &str) -> HistoryEntry {
    HistoryEntry {
        id: id.to_string(),
        at,
        source: HistorySource::You,
        by: None,
        label: None,
        text: text.to_string(),
    }
}

fn clock(start: u64) -> (Arc<AtomicU64>, Box<dyn Fn() -> u64 + Send + Sync>) {
    let now = Arc::new(AtomicU64::new(start));
    let reader = Arc::clone(&now);
    (now, Box::new(move || reader.load(Ordering::SeqCst)))
}

fn options(source: HistorySource) -> RecordOptions {
    RecordOptions {
        source,
        by: None,
        label: Some("Saved".to_string()),
        at: None,
    }
}

#[test]
fn prune_keeps_the_newest_within_the_count_cap() {
    let entries: Vec<HistoryEntry> = (0..5)
        .map(|i| entry(&format!("e{i}"), 1000 + i, "x"))
        .collect();
    let kept = prune_entries(&entries, 2000, &caps(2, DAY, 1000));
    let ids: Vec<&str> = kept.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, vec!["e3", "e4"]);
}

#[test]
fn prune_drops_entries_older_than_the_age_cap_but_keeps_the_newest() {
    let entries = vec![entry("old", 0, "a"), entry("older", 1, "b")];
    let kept = prune_entries(&entries, 10 * DAY, &caps(10, DAY, 1000));
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id, "older");
}

#[test]
fn prune_stops_at_the_byte_cap_but_always_keeps_the_newest_entry() {
    let entries = vec![
        entry("a", 1, "aaaa"),
        entry("b", 2, "bbbb"),
        entry("c", 3, &"c".repeat(50)),
    ];
    let kept = prune_entries(&entries, 4, &caps(10, DAY, 10));
    let ids: Vec<&str> = kept.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, vec!["c"]);
    let roomy = prune_entries(&entries[..2], 4, &caps(10, DAY, 10));
    assert_eq!(roomy.len(), 2);
}

#[test]
fn records_lists_and_reads_versions_newest_first() {
    let root = temp_folder("history-store");
    let (now, read_clock) = clock(1_000);
    let store = HistoryStore::with_options(
        root.join("history"),
        caps(200, 30 * DAY, 1 << 20),
        read_clock,
    );
    let project = root.join("project");
    fs::create_dir_all(&project).expect("project");
    let folder = project.to_string_lossy().into_owned();
    assert!(store.record(&folder, "a.txt", "first", options(HistorySource::You)));
    now.store(2_000, Ordering::SeqCst);
    assert!(store.record(&folder, "a.txt", "second", options(HistorySource::Agent)));
    let listed = store.list(&folder, "a.txt");
    assert_eq!(
        listed.iter().map(|item| item.size).collect::<Vec<_>>(),
        vec![6, 5]
    );
    assert_eq!(listed[0].source, HistorySource::Agent);
    assert_eq!(
        store.read(&folder, "a.txt", &listed[1].id).as_deref(),
        Some("first")
    );
    assert_eq!(store.read(&folder, "a.txt", "unknown"), None);
}

#[test]
fn skips_identical_text_oversized_text_and_other_files_do_not_mix() {
    let root = temp_folder("history-dupes");
    let (_now, read_clock) = clock(5_000);
    let store = HistoryStore::with_options(
        root.join("history"),
        caps(200, 30 * DAY, 1 << 20),
        read_clock,
    );
    let folder = root.join("project").to_string_lossy().into_owned();
    assert!(store.record(&folder, "a.txt", "same", options(HistorySource::You)));
    assert!(!store.record(&folder, "a.txt", "same", options(HistorySource::You)));
    assert!(store.record(&folder, "b.txt", "same", options(HistorySource::You)));
    assert_eq!(store.list(&folder, "a.txt").len(), 1);
    let big = "x".repeat(1024 * 1024 + 1);
    assert!(!store.record(&folder, "a.txt", &big, options(HistorySource::You)));
}

#[test]
fn flush_writes_files_that_a_new_store_reads_back() {
    let root = temp_folder("history-flush");
    let history_root = root.join("history");
    let folder = root.join("project").to_string_lossy().into_owned();
    let (_now, read_clock) = clock(7_000);
    let store = HistoryStore::with_options(
        history_root.clone(),
        caps(200, 30 * DAY, 1 << 20),
        read_clock,
    );
    assert!(store.record(
        &folder,
        "notes.md",
        "kept on disk",
        options(HistorySource::Buffer)
    ));
    assert!(store.pending());
    store.flush().expect("flush should write");
    assert!(!store.pending());
    let (_later, later_clock) = clock(8_000);
    let reopened =
        HistoryStore::with_options(history_root, caps(200, 30 * DAY, 1 << 20), later_clock);
    let listed = reopened.list(&folder, "notes.md");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        reopened.read(&folder, "notes.md", &listed[0].id).as_deref(),
        Some("kept on disk")
    );
}

#[test]
fn snapshots_accept_only_buffer_or_disk_sources() {
    let root = temp_folder("history-snapshot");
    let (_now, read_clock) = clock(9_000);
    let store = HistoryStore::with_options(
        root.join("history"),
        caps(200, 30 * DAY, 1 << 20),
        read_clock,
    );
    let folder = root.join("project").to_string_lossy().into_owned();
    assert_eq!(
        history_snapshot(&store, &folder, "a.txt", "draft", HistorySource::Buffer),
        Ok(())
    );
    assert_eq!(
        history_snapshot(&store, &folder, "a.txt", "disk", HistorySource::Disk),
        Ok(())
    );
    assert_eq!(
        history_snapshot(&store, &folder, "a.txt", "x", HistorySource::You),
        Err("Invalid snapshot.".to_string())
    );
    let versions = history_versions(&store, &folder, "a.txt", false);
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].label.as_deref(), Some("Disk version kept"));
}

#[test]
fn reads_refuse_unknown_versions_and_bad_commits() {
    let root = temp_folder("history-read");
    let (_now, read_clock) = clock(1);
    let store = HistoryStore::with_options(
        root.join("history"),
        caps(200, 30 * DAY, 1 << 20),
        read_clock,
    );
    let folder = root.join("project").to_string_lossy().into_owned();
    assert_eq!(
        history_read(&store, &folder, "a.txt", "gone"),
        Err("That version is no longer kept.".to_string())
    );
    assert_eq!(
        history_read(&store, &folder, "a.txt", "git:not-a-hash"),
        Err("Unknown commit.".to_string())
    );
}

#[test]
fn targets_must_be_project_files() {
    let root = temp_folder("history-target");
    fs::create_dir_all(root.join("src")).expect("src");
    fs::write(root.join("src").join("a.txt"), "x").expect("file");
    let folder = root.to_string_lossy().into_owned();
    assert_eq!(
        history_target(&folder, "src/a.txt"),
        Ok("src/a.txt".to_string())
    );
    assert!(history_target(&folder, "../outside.txt").is_err());
}
