//! Sanitization and defaults for per-project DevOps settings.

use serde_json::{Map, Value};

/// The safe settings used for a project.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PrProjectSettings {
    pub merge_command: String,
    pub merge_confirmed: bool,
    pub tidy_up: bool,
}

/// Sanitizes settings, retaining only known project ids and supported fields.
pub fn sanitize_pr_settings(value: &Value, project_ids: &[String]) -> Map<String, Value> {
    let mut output = Map::new();
    let Some(entries) = value.as_object() else {
        return output;
    };
    for (id, raw) in entries {
        if !project_ids.iter().any(|known| known == id) {
            continue;
        }
        let Some(raw) = raw.as_object() else {
            continue;
        };
        let command = raw
            .get("mergeCommand")
            .and_then(Value::as_str)
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let command: String = command.chars().take(200).collect();
        output.insert(id.clone(), serde_json::json!({ "mergeCommand": command, "mergeConfirmed": raw.get("mergeConfirmed").and_then(Value::as_bool) == Some(true), "tidyUp": raw.get("tidyUp").and_then(Value::as_bool) == Some(true) }));
    }
    output
}

/// Returns the configured merge command or the default command.
pub fn effective_merge_command(command: &str) -> &str {
    if command.is_empty() {
        "gh pr merge <n> --squash"
    } else {
        command
    }
}
