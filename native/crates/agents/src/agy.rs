//! Parsing Antigravity history entries and formatting their session titles.

use serde_json::Value;

/// One conversation referenced by Antigravity's `history.jsonl` file.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    /// Conversation identifier used as the directory under `brain`.
    pub conversation_id: String,
    /// Workspace path recorded by Antigravity.
    pub workspace: String,
    /// Display text shown as the conversation title.
    pub display: String,
    /// Last numeric timestamp recorded for this conversation, or zero.
    pub timestamp: f64,
}

/// Parses valid history records, retaining the first display value and last numeric timestamp.
pub fn parse_history(text: &str) -> Vec<HistoryEntry> {
    let mut entries: Vec<HistoryEntry> = Vec::new();
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(id) = value.get("conversationId").and_then(Value::as_str) else {
            continue;
        };
        let Some(workspace) = value.get("workspace").and_then(Value::as_str) else {
            continue;
        };
        if id.is_empty()
            || workspace.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            continue;
        }
        let Some(index) = entries.iter().position(|entry| entry.conversation_id == id) else {
            entries.push(HistoryEntry {
                conversation_id: id.to_string(),
                workspace: workspace.to_string(),
                display: value
                    .get("display")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                timestamp: value
                    .get("timestamp")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
            });
            continue;
        };
        entries[index].workspace = workspace.to_string();
        if let Some(timestamp) = value.get("timestamp").and_then(Value::as_f64) {
            entries[index].timestamp = timestamp;
        }
    }
    entries
}

/// Collapses whitespace and truncates a display title to 80 characters.
pub fn title(display: &str) -> String {
    let collapsed = display.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = collapsed.chars().take(80).collect();
    if trimmed.is_empty() {
        "Antigravity session".into()
    } else {
        trimmed
    }
}
