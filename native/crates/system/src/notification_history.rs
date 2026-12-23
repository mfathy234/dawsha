//! The saved notification center history, stored as `notification-history.json` in Dawsha 1's format.

use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const MAX_NOTIFICATIONS: usize = 200;
const MAX_MESSAGE: usize = 500;
const MAX_GROUP: usize = 120;
const MAX_PANE_ID: usize = 200;
const FILE_NAME: &str = "notification-history.json";
const SOURCES: [&str; 7] = ["needs", "done", "limit", "pr", "http", "service", "app"];
const VIEWS: [&str; 6] = ["http", "services", "files", "work", "home", "brief"];

/// Keeps the first `max` characters without an ellipsis, as Dawsha 1's `slice` does.
fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Sanitizes persisted notification entries to the Dawsha 1 history format: newest first, capped, no duplicates.
pub fn sanitize_notifications(value: &Value) -> Vec<Value> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for item in items {
        let Some(entry) = clean_entry(item) else {
            continue;
        };
        let id = entry["id"].as_i64().unwrap_or_default();
        if seen.insert(id) {
            out.push(entry);
        }
    }
    out.sort_by(|a, b| {
        let at = |v: &Value| v["at"].as_f64().unwrap_or(0.0);
        let id = |v: &Value| v["id"].as_i64().unwrap_or_default();
        at(b).total_cmp(&at(a)).then_with(|| id(b).cmp(&id(a)))
    });
    out.truncate(MAX_NOTIFICATIONS);
    out
}

fn clean_entry(item: &Value) -> Option<Value> {
    let id = item.get("id").filter(|v| v.is_i64())?.clone();
    let message = item
        .get("message")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())?;
    let at = item
        .get("at")
        .filter(|v| v.as_f64().is_some_and(f64::is_finite))?
        .clone();
    let kind = item
        .get("kind")
        .and_then(Value::as_str)
        .filter(|kind| matches!(*kind, "error" | "needs"))
        .unwrap_or("info");
    let source = item
        .get("source")
        .and_then(Value::as_str)
        .filter(|source| SOURCES.contains(source))
        .unwrap_or("app");
    let mut clean = Map::new();
    clean.insert("id".into(), id);
    clean.insert("message".into(), json!(cut(message, MAX_MESSAGE)));
    clean.insert("kind".into(), json!(kind));
    clean.insert("source".into(), json!(source));
    clean.insert("at".into(), at);
    clean.insert(
        "read".into(),
        json!(item.get("read").and_then(Value::as_bool).unwrap_or(false)),
    );
    if let Some(group) = item
        .get("group")
        .and_then(Value::as_str)
        .filter(|group| !group.trim().is_empty())
    {
        clean.insert("group".into(), json!(cut(group, MAX_GROUP)));
    }
    if let Some(target) = item.get("target").and_then(clean_target) {
        clean.insert("target".into(), target);
    }
    Some(Value::Object(clean))
}

/// Keeps only the fields a notification target needs, so a stored entry cannot carry extra data.
fn clean_target(value: &Value) -> Option<Value> {
    match value.get("type").and_then(Value::as_str)? {
        "pane" => {
            let pane = value.get("paneId").and_then(Value::as_str)?;
            (!pane.is_empty() && pane.chars().count() <= MAX_PANE_ID)
                .then(|| json!({"type": "pane", "paneId": pane}))
        }
        "view" => {
            let view = value.get("view").and_then(Value::as_str)?;
            VIEWS
                .contains(&view)
                .then(|| json!({"type": "view", "view": view}))
        }
        _ => None,
    }
}

/// Loads the saved history from a caller supplied folder. A missing, unreadable or invalid file gives an empty list.
pub fn load_notifications(folder: impl AsRef<Path>) -> Vec<Value> {
    let path = folder.as_ref().join(FILE_NAME);
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .map_or_else(Vec::new, |value| sanitize_notifications(&value))
}

/// Saves sanitized history through a temporary file, so a crash cannot leave a half-written list.
pub fn save_notifications(folder: impl AsRef<Path>, list: &Value) -> Result<(), String> {
    let folder = folder.as_ref();
    fs::create_dir_all(folder)
        .map_err(|_| "Notification history folder could not be created.".to_string())?;
    let bytes = serde_json::to_vec(&sanitize_notifications(list))
        .map_err(|_| "Notification history could not be encoded.".to_string())?;
    let path = folder.join(FILE_NAME);
    let temp = folder.join(format!("{FILE_NAME}.tmp"));
    fs::write(&temp, bytes)
        .and_then(|()| fs::rename(&temp, &path))
        .map_err(|_| {
            let _ = fs::remove_file(&temp);
            "Notification history could not be saved.".to_string()
        })
}
