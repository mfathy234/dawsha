//! Saved notification history, ported from the Electron notification center tests and the DataFile round trip.
mod common;

use dawsha_system::{load_notifications, sanitize_notifications, save_notifications};
use serde_json::{json, Value};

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
fn treats_anything_that_is_not_a_list_as_empty() {
    assert!(sanitize_notifications(&json!({})).is_empty());
    assert!(sanitize_notifications(&Value::Null).is_empty());
}

#[test]
fn cuts_long_messages_to_500_characters_without_an_ellipsis() {
    let clean = sanitize_notifications(&json!([{"id": 1, "message": "x".repeat(900), "at": 1}]));
    assert_eq!(clean[0]["message"].as_str().map(str::len), Some(500));
    assert!(!clean[0]["message"]
        .as_str()
        .unwrap_or_default()
        .contains('…'));
}

#[test]
fn keeps_only_the_fields_a_target_needs() {
    let clean = sanitize_notifications(&json!([{
        "id": 1, "message": "m", "at": 1,
        "target": {"type": "pane", "paneId": "p1", "extra": "secret"}
    }]));
    assert_eq!(clean[0]["target"], json!({"type": "pane", "paneId": "p1"}));
}

#[test]
fn caps_the_list_at_200_newest_first() {
    let items: Vec<Value> = (1..=250)
        .map(|id| json!({"id": id, "message": "m", "at": id}))
        .collect();
    let clean = sanitize_notifications(&Value::Array(items));
    assert_eq!(clean.len(), 200);
    assert_eq!(clean[0]["id"], 250);
}

#[test]
fn truncates_group_names_to_120_characters() {
    let clean = sanitize_notifications(
        &json!([{"id": 1, "message": "m", "at": 1, "group": "ع".repeat(200)}]),
    );
    assert_eq!(
        clean[0]["group"].as_str().map(|g| g.chars().count()),
        Some(120)
    );
}

#[test]
fn saves_and_loads_the_same_list_and_a_missing_file_is_empty() {
    let folder = common::temp_folder("history");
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

#[test]
fn an_invalid_file_loads_as_an_empty_list() {
    let folder = common::temp_folder("history-invalid");
    let _ = std::fs::create_dir_all(&folder);
    std::fs::write(folder.join("notification-history.json"), b"{not json").expect("write");
    assert!(load_notifications(&folder).is_empty());
    let _ = std::fs::remove_dir_all(folder);
}
