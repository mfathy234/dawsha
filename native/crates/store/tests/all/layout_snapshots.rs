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
