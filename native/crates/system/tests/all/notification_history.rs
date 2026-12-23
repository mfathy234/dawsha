//! Saved notification history, ported from the Dawsha 1 notification center tests and the DataFile round trip.
use dawsha_system::{load_notifications, sanitize_notifications, save_notifications};
use serde_json::json;

#[test]
fn rejects_broken_records_unknown_sources_and_bad_targets_when_loading() {
    let loaded = sanitize_notifications(&json!([
        {"id": 1, "message": "ok", "kind": "error", "source": "bogus", "at": 10, "read": true, "target": {"type": "view", "view": "hacker"}},
        {"id": 1, "message": "duplicate id", "at": 11},
        {"id": "x", "message": "bad id", "at": 1},
        {"id": 3, "message": "   ", "at": 1},
        {"id": 4, "message": "target", "at": 12, "source": "service", "target": {"type": "view", "view": "services"}},
        null,
        "text"
    ]));
    let ids: Vec<i64> = loaded
        .iter()
        .map(|e| e["id"].as_i64().unwrap_or_default())
        .collect();
    assert_eq!(ids, vec![4, 1]);
    assert_eq!(loaded[1]["source"], "app");
    assert_eq!(loaded[1]["kind"], "error");
    assert_eq!(loaded[1]["read"], true);
    assert!(loaded[1].get("target").is_none());
    assert_eq!(
        loaded[0]["target"],
        json!({"type": "view", "view": "services"})
    );
}

#[test]
fn saves_and_loads_the_same_list_and_a_missing_file_is_empty() {
    let folder = crate::common::temp_folder("history");
    let _ = std::fs::remove_dir_all(&folder);
    assert!(load_notifications(&folder).is_empty());
    let data = json!([
        {"id": 1, "message": "قديم", "kind": "bad", "source": "wat", "at": 1, "read": false},
        {"id": 2, "message": "أحدث", "at": 2, "source": "done", "kind": "needs", "target": {"type": "pane", "paneId": "p"}},
        {"id": 2, "message": "duplicate", "at": 3}
    ]);
    save_notifications(&folder, &data).expect("save");
    let clean = sanitize_notifications(&data);
    assert_eq!(clean.len(), 2);
    assert_eq!(load_notifications(&folder), clean);
    assert!(!folder.join("notification-history.json.tmp").exists());
    let _ = std::fs::remove_dir_all(folder);
}
