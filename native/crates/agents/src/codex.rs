//! Module for parsing and processing Codex CLI session data.

use serde_json::Value;
use std::collections::HashMap;

/// Metadata representing a rollout session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutMeta {
    pub session_id: String,
    pub cwd: String,
    pub headless: bool,
    pub subagent: bool,
    pub forked_from_id: Option<String>,
}

/// Extracts the UUID from a Codex rollout filename.
/// The name must start with "rollout-" and end with ".jsonl".
/// It identifies the last 36 characters as a UUID if preceded by a dash in the middle section.
pub fn rollout_id(file_name: &str) -> Option<String> {
    if !file_name.starts_with("rollout-") || !file_name.ends_with(".jsonl") {
        return None;
    }

    let chars: Vec<char> = file_name.chars().collect();
    let prefix_len = 8; // "rollout-"
    let suffix_len = 6; // ".jsonl"

    if chars.len() < prefix_len + suffix_len {
        return None;
    }

    let middle_end = chars.len() - suffix_len;
    let middle_part = chars.get(prefix_len..middle_end)?;

    // The requirement states the last 36 chars of the middle part must be a UUID,
    // and the char just before those 36 must be '-'. This implies the middle part
    // must have at least 37 characters.
    if middle_part.len() < 37 {
        return None;
    }

    let uuid_start = middle_part.len() - 36;
    let char_before_uuid = middle_part.get(uuid_start - 1)?;

    if *char_before_uuid != '-' {
        return None;
    }

    let uuid_chars = middle_part.get(uuid_start..)?;
    let uuid_str: String = uuid_chars.iter().collect();

    // Validate UUID format: 8-4-4-4-12 hex digits with '-' between
    let parts: Vec<&str> = uuid_str.split('-').collect();
    let lengths = [8, 4, 4, 4, 12];
    let ok = parts.len() == lengths.len()
        && parts
            .iter()
            .zip(lengths)
            .all(|(part, len)| part.len() == len && part.chars().all(|c| c.is_ascii_hexdigit()));
    if !ok {
        return None;
    }

    Some(uuid_str)
}

/// Parses the first line of a session file to extract rollout metadata.
pub fn parse_meta(first_line: &str) -> Option<RolloutMeta> {
    let v: Value = serde_json::from_str(first_line).ok()?;
    let meta_type = v.get("type")?.as_str()?;
    if meta_type != "session_meta" {
        return None;
    }

    let payload = v.get("payload")?;
    if !payload.is_object() {
        return None;
    }

    let id = payload.get("id")?.as_str()?.to_string();
    let cwd = payload.get("cwd")?.as_str()?.to_string();
    let _timestamp = payload.get("timestamp")?.as_str()?;

    let originator = payload.get("originator").and_then(|v| v.as_str());
    let source = payload.get("source");

    let headless = originator == Some("codex_exec")
        || source.and_then(|s| s.as_str()) == Some("exec")
        || source.is_some_and(|s| s.is_object());

    let thread_source = payload.get("thread_source").and_then(|v| v.as_str());
    let subagent_in_source = source.is_some_and(|s| s.is_object() && s.get("subagent").is_some());

    let subagent = thread_source == Some("subagent") || subagent_in_source;
    let forked_from_id = payload
        .get("forked_from_id")
        .and_then(Value::as_str)
        .map(str::to_string);

    Some(RolloutMeta {
        session_id: id,
        cwd,
        headless,
        subagent,
        forked_from_id,
    })
}

/// Parses a session index file to map session IDs to trimmed thread names.
pub fn thread_names(index: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in index.split('\n') {
        let trimmed = line.trim_matches(|c| c == '\r' || c == ' ');
        if trimmed.is_empty() {
            continue;
        }

        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            let id = v.get("id").and_then(|i| i.as_str());
            let name = v.get("thread_name").and_then(|n| n.as_str());

            if let (Some(id), Some(name)) = (id, name) {
                let trimmed_name = name.trim();
                if !trimmed_name.is_empty() {
                    map.insert(id.to_string(), trimmed_name.to_string());
                }
            }
        }
    }
    map
}

/// Compares two folder paths for equality after normalization.
pub fn same_folder(a: &str, b: &str) -> bool {
    let normalize = |s: &str| -> String {
        let mut res = s.replace('\\', "/");
        while res.ends_with('/') {
            res.truncate(res.len() - 1);
        }
        res.to_lowercase()
    };

    normalize(a) == normalize(b)
}
