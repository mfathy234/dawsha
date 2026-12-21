//! The notification history list: the entries the Electron app and this preview keep in the data folder,
//! grouped by project the way the Electron notification list groups them, with the unread count and the clear.

use dawsha_system::{load_notifications, save_notifications};
use serde_json::{json, Value};
use std::path::Path;

/// The group of an entry that has no project name (Electron's `GENERAL_GROUP`).
pub const GENERAL_GROUP: &str = "General";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub id: i64,
    pub message: String,
    pub kind: String,
    pub source: String,
    pub at: i64,
    pub read: bool,
    pub group: Option<String>,
}

impl HistoryRow {
    /// The group name shown for this row.
    pub fn group_name(&self) -> &str {
        self.group
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(GENERAL_GROUP)
    }
}

/// Reads the saved history from `folder`, newest first.
pub fn rows(folder: &Path) -> Vec<HistoryRow> {
    let mut rows: Vec<HistoryRow> = load_notifications(folder)
        .iter()
        .filter_map(parse_row)
        .collect();
    rows.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
    rows
}

fn parse_row(value: &Value) -> Option<HistoryRow> {
    Some(HistoryRow {
        id: value.get("id")?.as_i64()?,
        message: value.get("message")?.as_str()?.to_string(),
        kind: value
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("info")
            .to_string(),
        source: value
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        at: value.get("at").and_then(Value::as_i64).unwrap_or(0),
        read: value.get("read").and_then(Value::as_bool).unwrap_or(true),
        group: value
            .get("group")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

pub fn unread_count(rows: &[HistoryRow]) -> usize {
    rows.iter().filter(|row| !row.read).count()
}

/// The rows the list shows: all of them, or only the unread ones.
pub fn visible(rows: &[HistoryRow], unread_only: bool) -> Vec<&HistoryRow> {
    rows.iter()
        .filter(|row| !unread_only || !row.read)
        .collect()
}

/// The visible rows by group, in the order each group first appears, newest first inside a group.
pub fn groups<'a>(rows: &[&'a HistoryRow]) -> Vec<(String, Vec<&'a HistoryRow>)> {
    let mut out: Vec<(String, Vec<&'a HistoryRow>)> = Vec::new();
    for row in rows {
        let name = row.group_name();
        match out.iter_mut().find(|(group, _)| group == name) {
            Some((_, entries)) => entries.push(row),
            None => out.push((name.to_string(), vec![row])),
        }
    }
    out
}

/// What Clear all is about to remove: "12 notifications (Smoke 5, General 7)".
pub fn clear_summary(rows: &[HistoryRow]) -> String {
    let refs: Vec<&HistoryRow> = rows.iter().collect();
    let noun = format!(
        "{} notification{}",
        rows.len(),
        if rows.len() == 1 { "" } else { "s" }
    );
    let groups = groups(&refs);
    if groups.len() < 2 {
        return noun;
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(name, entries)| format!("{name} {}", entries.len()))
        .collect();
    format!("{noun} ({})", parts.join(", "))
}

/// Empties the saved history in `folder`.
pub fn clear(folder: &Path) -> Result<(), String> {
    save_notifications(folder, &json!([]))
}
