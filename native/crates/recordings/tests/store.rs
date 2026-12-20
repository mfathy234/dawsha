mod support;

use dawsha_recordings::format::{DAY_MS, MAX_READ_BYTES};
use dawsha_recordings::{Clock, ReadError, Recorder, RecordingStore, Retention, Size};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};
use support::{info, temp_dir, FakeClock};

const NOW: i64 = 1_760_000_000_000;
const SIZE: Size = Size { cols: 80, rows: 24 };

fn keep(days: i64) -> Retention {
    Retention {
        keep_days: days,
        max_bytes: 1024 * 1024 * 1024,
    }
}

fn no_live() -> HashSet<String> {
    HashSet::new()
}

fn set_age(path: &Path, ms: i64) {
    let when = UNIX_EPOCH + Duration::from_millis(u64::try_from(ms).unwrap_or(0));
    fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(when)
        .expect("set time");
}

fn set_pair_age(root: &Path, id: &str, ms: i64) {
    set_age(&root.join(format!("{id}.cast")), ms);
    set_age(&root.join(format!("{id}.json")), ms);
}

/// Records one terminal session through the recorder and ages its files to `ms`.
fn record(root: &Path, clock: &Arc<FakeClock>, terminal: &str, text: &str, ms: i64) -> String {
    let mut recorder = Recorder::new(root.to_path_buf(), clock.clone() as Arc<dyn Clock>);
    recorder.set_enabled(true);
    let id = recorder
        .start(terminal, info("claude"), SIZE)
        .expect("start")
        .expect("id");
    recorder.output(terminal, text.as_bytes()).expect("output");
    recorder.stop(terminal, Some(0)).expect("stop");
    set_pair_age(root, &id, ms);
    id
}

fn store_in(name: &str) -> (PathBuf, RecordingStore, Arc<FakeClock>) {
    let root = temp_dir(name).join("recordings");
    let clock = FakeClock::new(NOW);
    (root.clone(), RecordingStore::new(root), clock)
}

#[test]
fn a_recording_written_in_the_electron_format_lists_and_reads() {
    let (root, store, _clock) = store_in("electron");
    let day = root.join("2026-10-15");
    fs::create_dir_all(&day).expect("day");
    let header = r#"{"version":2,"width":100,"height":30,"timestamp":1760000000,"title":"Add retry","env":{"TERM":"xterm-256color"}}"#;
    fs::write(
        day.join("term-a-1.cast"),
        format!("{header}\n[0.5,\"o\",\"مرحبا\\r\\n\"]\n[1.25,\"m\",\"prompt\"]\n"),
    )
    .expect("cast");
    let sidecar = r#"{"id":"2026-10-15/term-a-1","terminalId":"term-a","projectId":null,"projectName":"Billing","agent":"claude","title":"Add retry","cwd":"C:\\work\\billing","startedAt":1760000000000,"endedAt":1760000005000,"exitCode":0,"endReason":null,"cols":100,"rows":30}"#;
    fs::write(day.join("term-a-1.json"), sidecar).expect("json");

    let listed = store.list(&no_live());
    assert_eq!(listed.len(), 1);
    let item = &listed[0];
    assert_eq!(item.meta.id, "2026-10-15/term-a-1");
    assert_eq!(item.meta.project_name, "Billing");
    assert_eq!(item.meta.agent, "claude");
    assert_eq!(item.meta.cwd, "C:\\work\\billing");
    assert_eq!(item.meta.ended_at, Some(1_760_000_005_000));
    assert_eq!(item.meta.exit_code, Some(0));
    assert!(!item.live);
    assert_eq!(
        item.bytes,
        fs::metadata(day.join("term-a-1.cast")).expect("m").len()
    );

    let text = store.read("2026-10-15/term-a-1").expect("read");
    assert!(text.contains("مرحبا"));
    assert_eq!(text.lines().count(), 3);
}

#[test]
fn list_is_newest_first_and_marks_live_recordings() {
    let (root, store, clock) = store_in("list");
    let first = record(&root, &clock, "a", "one", NOW - 2_000);
    clock.advance(1_000);
    let second = record(&root, &clock, "b", "two", NOW - 1_000);
    let live: HashSet<String> = [first.clone()].into_iter().collect();
    let listed = store.list(&live);
    let ids: Vec<&str> = listed.iter().map(|s| s.meta.id.as_str()).collect();
    assert_eq!(ids, vec![second.as_str(), first.as_str()]);
    assert!(!listed[0].live);
    assert!(listed[1].live);
    assert!(listed[1].bytes > 0);
}

#[test]
fn stats_count_recordings_and_add_cast_and_sidecar_bytes() {
    let (root, store, clock) = store_in("stats");
    let id = record(&root, &clock, "a", "payload", NOW);
    let expected = fs::metadata(root.join(format!("{id}.cast")))
        .expect("cast")
        .len()
        + fs::metadata(root.join(format!("{id}.json")))
            .expect("json")
            .len();
    let stats = store.stats();
    assert_eq!(stats.count, 1);
    assert_eq!(stats.bytes, expected);
}

#[test]
fn read_refuses_ids_outside_the_folder_and_missing_recordings() {
    let (root, store, clock) = store_in("read");
    record(&root, &clock, "a", "content", NOW);
    assert!(matches!(
        store.read("../../etc/passwd"),
        Err(ReadError::UnknownRecording)
    ));
    assert_eq!(
        store.read("../x").err().map(|e| e.to_string()),
        Some("Unknown recording.".to_string())
    );
    assert!(matches!(
        store.read("2026-10-15/missing"),
        Err(ReadError::Unavailable)
    ));
}

#[test]
fn read_refuses_recordings_over_the_replay_limit() {
    let (root, store, _clock) = store_in("large");
    let day = root.join("2026-10-15");
    fs::create_dir_all(&day).expect("day");
    let file = fs::File::create(day.join("big.cast")).expect("create");
    file.set_len(MAX_READ_BYTES + 1).expect("sparse");
    assert!(matches!(
        store.read("2026-10-15/big"),
        Err(ReadError::TooLarge)
    ));
}

#[test]
fn cleanup_deletes_recordings_past_the_keep_window_and_spares_live_ones() {
    let (root, store, clock) = store_in("keepwindow");
    let old = record(&root, &clock, "old", "old", NOW - 30 * DAY_MS);
    let fresh = record(&root, &clock, "fresh", "fresh", NOW - DAY_MS);
    let live_old = record(&root, &clock, "live", "live", NOW - 40 * DAY_MS);
    let live: HashSet<String> = [live_old.clone()].into_iter().collect();
    let doomed = store.cleanup(NOW, keep(14), &live);
    assert_eq!(doomed, vec![old.clone()]);
    let remaining: Vec<String> = store.list(&live).into_iter().map(|s| s.meta.id).collect();
    assert!(remaining.contains(&fresh));
    assert!(remaining.contains(&live_old));
    assert!(!remaining.contains(&old));
}

#[test]
fn cleanup_deletes_the_oldest_recordings_when_the_total_passes_the_cap() {
    let (root, store, clock) = store_in("cap");
    let big = "x".repeat(30 * 1024 * 1024);
    let a = record(&root, &clock, "a", &big, NOW - 3 * DAY_MS);
    let b = record(&root, &clock, "b", &big, NOW - 2 * DAY_MS);
    let c = record(&root, &clock, "c", "small", NOW - DAY_MS);
    let capped = Retention {
        keep_days: 14,
        max_bytes: 50 * 1024 * 1024,
    };
    assert_eq!(store.cleanup(NOW, capped, &no_live()), vec![a]);
    let mut left: Vec<String> = store
        .list(&no_live())
        .into_iter()
        .map(|s| s.meta.id)
        .collect();
    left.sort();
    let mut expected = vec![b, c];
    expected.sort();
    assert_eq!(left, expected);
}

#[test]
fn delete_all_skips_live_recordings_and_prunes_empty_day_folders() {
    let (root, store, clock) = store_in("deleteall");
    record(&root, &clock, "done", "done", NOW);
    let mut recorder = Recorder::new(root.clone(), clock.clone() as Arc<dyn Clock>);
    recorder.set_enabled(true);
    recorder
        .start("live", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.output("live", b"running").expect("output");
    recorder.flush().expect("flush");
    assert_eq!(store.delete_all(&recorder.active_ids()), 1);
    let remaining = store.list(&recorder.active_ids());
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].live);
    recorder.close_all().expect("close");
    assert_eq!(store.delete_all(&no_live()), 1);
    assert!(fs::read_dir(&root).expect("root").next().is_none());
}

#[test]
fn cleanup_closes_orphaned_recordings_and_removes_old_casts_without_sidecars() {
    let (root, store, clock) = store_in("orphans");
    let id = record(&root, &clock, "crashed", "x", NOW - DAY_MS);
    let sidecar = root.join(format!("{id}.json"));
    let mut meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&sidecar).expect("read")).expect("json");
    meta["endedAt"] = serde_json::Value::Null;
    fs::write(&sidecar, meta.to_string()).expect("write");
    set_pair_age(&root, &id, NOW - DAY_MS);

    let day = root.join("2025-01-01");
    fs::create_dir_all(&day).expect("day");
    let old = day.join("old-orphan.cast");
    let recent = day.join("recent-orphan.cast");
    fs::write(&old, "x").expect("old");
    fs::write(&recent, "x").expect("recent");
    set_age(&old, NOW - 60 * DAY_MS);
    set_age(&recent, NOW - DAY_MS);

    assert!(store.cleanup(NOW, keep(14), &no_live()).is_empty());
    let listed = store.list(&no_live());
    assert_eq!(listed.len(), 1);
    assert!(listed[0].meta.ended_at.is_some());
    assert!(!old.exists());
    assert!(recent.exists());
}

#[test]
fn scan_ignores_folders_and_files_it_does_not_own() {
    let (root, store, clock) = store_in("foreign");
    record(&root, &clock, "a", "x", NOW);
    fs::write(root.join("notes.txt"), "keep me").expect("notes");
    fs::create_dir_all(root.join("notes")).expect("folder");
    fs::create_dir_all(root.join("2026-10-15")).expect("day");
    fs::write(root.join("2026-10-15").join("stray.txt"), "").expect("stray");
    assert_eq!(store.scan().len(), 1);
    store.delete_all(&no_live());
    assert!(root.join("notes.txt").exists());
    assert!(root.join("2026-10-15").join("stray.txt").exists());
}

#[test]
fn a_missing_root_lists_nothing_and_ensure_root_creates_it() {
    let (root, store, _clock) = store_in("missing");
    assert!(store.list(&no_live()).is_empty());
    assert_eq!(store.stats().count, 0);
    assert!(store.cleanup(NOW, keep(1), &no_live()).is_empty());
    assert_eq!(store.ensure_root().expect("root"), root);
    assert!(root.is_dir());
}
