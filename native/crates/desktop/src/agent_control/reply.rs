//! The JSON envelope every `dawsha agent` command answers with, and the plain words a person at a terminal reads instead.

use crate::cli_sessions::table;
use serde_json::{json, Value};

/// A successful envelope.
pub fn ok(result: Value) -> Value {
    json!({ "ok": true, "result": result })
}

/// A refusal envelope.
pub fn err(code: &str, message: impl Into<String>) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message.into() } })
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn list(result: &Value) -> String {
    let Some(sessions) = result.as_array().filter(|all| !all.is_empty()) else {
        return "No sessions.".into();
    };
    let rows: Vec<Vec<String>> = sessions
        .iter()
        .map(|s| {
            let id = text(s, "id");
            let you = s.get("self").and_then(Value::as_bool).unwrap_or(false);
            let by = s.get("openedBy").filter(|by| by.is_object());
            vec![
                if you {
                    format!("{id} (you)")
                } else {
                    id.to_string()
                },
                text(s, "name").to_string(),
                text(s, "agent").to_string(),
                text(s, "state").to_string(),
                by.map_or_else(
                    || "-".to_string(),
                    |by| format!("{} {}", text(by, "agent"), text(by, "id")),
                ),
                text(s, "cwd").to_string(),
            ]
        })
        .collect();
    table(&["ID", "NAME", "AGENT", "STATE", "OPENED BY", "CWD"], &rows)
}

/// What is printed: JSON for scripts and agents, words for a person.
pub fn render(command: Option<&str>, envelope: &Value, tty: bool) -> String {
    if !tty {
        return envelope.to_string();
    }
    if let Some(error) = envelope.get("error") {
        return format!("error {}: {}", text(error, "code"), text(error, "message"));
    }
    let result = &envelope["result"];
    match command {
        Some("list") => list(result),
        Some("skill") => result.as_str().unwrap_or_default().to_string(),
        Some("read") => text(result, "text").to_string(),
        Some("start") => format!("Started pane {}", text(result, "id")),
        Some("close") => format!("Closed pane {}", text(result, "id")),
        Some("prompt") => format!("Sent. State: {}", text(result, "state")),
        _ => format!("State: {}", text(result, "state")),
    }
}
