use dawsha_store::layout_snapshots::{LayoutSnapshotStore, LAYOUT_SNAPSHOT_LIMIT};
use serde_json::{json, Value};
use std::path::PathBuf;

const MINUTE: i64 = 60_000;

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dawsha-store-layout-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn workspace() -> Value {
    json!({"focusedIndex": 0, "panes": [{"projectId": "api", "activeIndex": 0, "fontSize": 14, "tabs": [{"agent": "claude", "label": "Task", "sessionId": "conversation"}]}]})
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
