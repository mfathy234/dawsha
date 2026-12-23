use dawsha_store::layout_snapshots::{
    describe_snapshot, LayoutSnapshot, LayoutSnapshotStore, LAYOUT_SNAPSHOT_INTERVAL_MS,
    LAYOUT_SNAPSHOT_LIMIT,
};
use serde_json::{json, Value};
use std::path::PathBuf;

const MINUTE: i64 = 60_000;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn workspace() -> Value {
    json!({"focusedIndex": 0, "panes": [{"projectId": "api", "activeIndex": 0, "fontSize": 14, "tabs": [{"agent": "claude", "label": "Task", "sessionId": "conversation"}]}]})
}

fn no_panes() -> Value {
    json!({"focusedIndex": 0, "panes": []})
}

fn read_file(path: &PathBuf) -> Value {
    serde_json::from_slice(&std::fs::read(path).expect("read")).expect("json")
}

#[test]
fn saves_open_panes_at_most_every_fifteen_minutes() {
    let dir = temp("snapshot-interval");
    let file = dir.join("layout-snapshots.json");
    let mut store = LayoutSnapshotStore::new(file.clone());
    let start = 1_000_000;
    store.capture(true, &workspace(), start).expect("capture");
    assert_eq!(LAYOUT_SNAPSHOT_INTERVAL_MS, 15 * MINUTE);
    store
        .capture(true, &workspace(), start + 15 * MINUTE - 1)
        .expect("capture");
    let saved = read_file(&file);
    assert_eq!(saved.as_array().map(Vec::len), Some(1));
    assert_eq!(saved[0], json!({"at": start, "workspace": workspace()}));
    store
        .capture(true, &workspace(), start + 15 * MINUTE)
        .expect("capture");
    assert_eq!(store.list().expect("list").len(), 2);
}

#[test]
fn keeps_the_newest_48_across_restarts() {
    let dir = temp("snapshot-limit");
    let file = dir.join("layout-snapshots.json");
    let mut store = LayoutSnapshotStore::new(file.clone());
    for index in 0..50_i64 {
        store
            .capture(true, &workspace(), 1_000_000 + index * 15 * MINUTE)
            .expect("capture");
    }
    let restored = LayoutSnapshotStore::new(file).list().expect("list");
    assert_eq!(restored.len(), LAYOUT_SNAPSHOT_LIMIT);
    assert_eq!(restored[0].at, 1_000_000 + 49 * 15 * MINUTE);
    assert!(restored.windows(2).all(|pair| pair[0].at > pair[1].at));
}

#[test]
fn a_corrupt_file_is_kept_aside_and_a_fresh_history_starts() {
    let dir = temp("snapshot-corrupt");
    let file = dir.join("layout-snapshots.json");
    std::fs::write(&file, "{broken").expect("write");
    let mut store = LayoutSnapshotStore::new(file.clone());
    assert!(store.list().expect("list").is_empty());
    assert!(!file.exists());
    let backup = std::fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .find(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("layout-snapshots.json.corrupt-"))
        })
        .expect("backup");
    assert_eq!(std::fs::read_to_string(&backup).expect("read"), "{broken");
    store.capture(true, &workspace(), 5).expect("capture");
    assert_eq!(store.list().expect("list").len(), 1);
}

#[test]
fn a_file_with_a_wrong_shape_is_treated_as_corrupt() {
    let dir = temp("snapshot-shape");
    let file = dir.join("layout-snapshots.json");
    std::fs::write(&file, r#"[{"at": 1, "workspace": {"panes": "no"}}]"#).expect("write");
    assert!(LayoutSnapshotStore::new(file.clone())
        .list()
        .expect("list")
        .is_empty());
    assert!(!file.exists());
}

#[test]
fn one_invalid_snapshot_rejects_the_whole_file() {
    let dir = temp("snapshot-mixed");
    let file = dir.join("layout-snapshots.json");
    let text = json!([{"at": 1, "workspace": workspace()}, {"at": -1, "workspace": workspace()}])
        .to_string();
    std::fs::write(&file, text).expect("write");
    assert!(LayoutSnapshotStore::new(file.clone())
        .list()
        .expect("list")
        .is_empty());
    assert!(!file.exists());
}

#[test]
fn does_not_write_while_disabled_or_for_an_empty_layout() {
    let dir = temp("snapshot-off");
    let file = dir.join("layout-snapshots.json");
    let mut store = LayoutSnapshotStore::new(file.clone());
    store.capture(false, &workspace(), 1).expect("capture");
    assert!(!file.exists());
    store.capture(true, &no_panes(), 1).expect("capture");
    assert!(!file.exists());
}

#[test]
fn creates_the_folder_and_leaves_no_temporary_file() {
    let dir = temp("snapshot-folder").join("userdata");
    let file = dir.join("layout-snapshots.json");
    LayoutSnapshotStore::new(file.clone())
        .capture(true, &workspace(), 9)
        .expect("capture");
    assert!(file.is_file());
    assert!(!dir.join("layout-snapshots.json.tmp").exists());
}

#[test]
fn a_snapshot_that_is_not_due_does_not_read_the_file() {
    let dir = temp("snapshot-not-due");
    let file = dir.join("layout-snapshots.json");
    let mut store = LayoutSnapshotStore::new(file.clone());
    store
        .capture(true, &workspace(), 1_000_000)
        .expect("capture");
    std::fs::write(&file, "{broken").expect("write");
    store
        .capture(true, &workspace(), 1_000_000 + MINUTE)
        .expect("capture");
    assert!(!dir.join("layout-snapshots.json.corrupt-").exists());
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "{broken");
}

#[test]
fn describes_panes_by_session_name_then_label() {
    let snapshot = LayoutSnapshot {
        at: 0,
        workspace: json!({"focusedIndex": 0, "panes": [
            {"projectId": "a", "activeIndex": 0, "tabs": [{"agent": "claude", "label": "Claude", "name": "Platforms"}]},
            {"projectId": "b", "activeIndex": 0, "tabs": [{"agent": "codex", "label": "Codex"}]}
        ]}),
    };
    assert_eq!(describe_snapshot(&snapshot), "2 panes: Platforms, Codex");
    let one = LayoutSnapshot {
        at: 0,
        workspace: json!({"focusedIndex": 0, "panes": [snapshot.workspace["panes"][0].clone()]}),
    };
    assert_eq!(describe_snapshot(&one), "1 pane: Platforms");
}

#[test]
fn describes_long_layouts_with_an_ellipsis_and_arabic_names() {
    let pane = |name: &str| json!({"projectId": "p", "activeIndex": 0, "tabs": [{"agent": "claude", "label": "x", "name": name}]});
    let snapshot = LayoutSnapshot {
        at: 0,
        workspace: json!({"focusedIndex": 0, "panes": [pane("مشروع"), pane("b"), pane("c"), pane("d"), pane("e")]}),
    };
    assert_eq!(describe_snapshot(&snapshot), "5 panes: مشروع, b, c, d, …");
}

#[test]
fn a_broken_file_is_kept_aside_and_never_replaced() {
    let folder = std::env::temp_dir().join(format!("dawsha-snapshots-kept-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let file = folder.join("layout-snapshots.json");
    std::fs::write(&file, "not json").expect("write");
    let workspace = serde_json::json!({"panes": [{"tabs": []}]});
    let kept = LayoutSnapshotStore::new(file.clone())
        .capture(true, &workspace, 1_000_000_000)
        .expect("capture")
        .expect("the broken file was kept");
    assert_eq!(std::fs::read_to_string(kept).expect("read"), "not json");
}
