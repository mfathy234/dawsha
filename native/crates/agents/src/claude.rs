//! Module for processing Claude Code session files and project slugs.

use serde_json::Value;

/// Maps a project folder path to its corresponding Claude slug.
/// Every character that is not an ASCII letter or digit becomes '-'.
pub fn project_slug(folder: &str) -> String {
    folder
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Extracts the session UUID from a Claude Code file name.
/// The filename must be exactly `<uuid>.jsonl` where uuid is 8-4-4-4-12 hex digits.
pub fn session_id(file_name: &str) -> Option<String> {
    let stem = file_name.strip_suffix(".jsonl")?;
    let parts: Vec<&str> = stem.split('-').collect();
    let lengths = [8, 4, 4, 4, 12];
    let ok = parts.len() == lengths.len()
        && parts
            .iter()
            .zip(lengths)
            .all(|(part, len)| part.len() == len && part.chars().all(|c| c.is_ascii_hexdigit()));
    ok.then(|| stem.to_string())
}

/// Extracts and tidies the session title from head and tail segments of a JSONL file: a title
/// the user set, else one Claude generated, else the first real prompt (head only).
pub fn session_title(head: &str, tail: &str) -> Option<String> {
    let records = |text: &str| -> Vec<Value> {
        text.lines()
            .filter(|line| line.starts_with('{'))
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(Value::is_object)
            .collect()
    };
    let head_records = records(head);
    let tail_records = records(tail);
    let all: Vec<&Value> = head_records.iter().chain(tail_records.iter()).collect();
    let last_title = |kind: &str, key: &str| {
        all.iter()
            .rev()
            .filter(|r| r.get("type").and_then(Value::as_str) == Some(kind))
            .filter_map(|r| r.get(key).and_then(Value::as_str))
            .next()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    };
    let prompt = || head_records.iter().find_map(is_real_prompt);
    last_title("custom-title", "customTitle")
        .or_else(|| last_title("ai-title", "aiTitle"))
        .or_else(prompt)
        .map(|n| tidy(&n))
}

/// Determines if a record is a real prompt and returns its trimmed text.
fn is_real_prompt(record: &Value) -> Option<String> {
    let obj = record.as_object()?;
    if obj.get("type").and_then(|v| v.as_str()) != Some("user") {
        return None;
    }
    if obj.get("isMeta").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }

    let msg = obj.get("message")?;
    let content = msg.get("content")?;

    let raw_text = if let Some(s) = content.as_str() {
        Some(s.to_string())
    } else if let Some(arr) = content.as_array() {
        let mut found_text = None;
        for item in arr {
            if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                found_text = item
                    .get("text")
                    .and_then(|v| v.as_str().map(|s| s.to_string()));
                break;
            }
        }
        found_text
    } else {
        None
    };

    let text = raw_text?;
    let trimmed = text.trim();

    if trimmed.is_empty() || trimmed.starts_with('<') {
        return None;
    }

    let prefixes = [
        "[Request interrupted",
        "Caveat:",
        "This session is being continued from a previous conversation",
        "Base directory for this skill:",
    ];

    for prefix in &prefixes {
        if trimmed.starts_with(prefix) {
            return None;
        }
    }

    Some(trimmed.to_string())
}

/// Collapses whitespace, trims, and truncates if longer than 80 characters.
fn tidy(text: &str) -> String {
    let mut collapsed = String::new();
    let mut last_was_whitespace = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !last_was_whitespace {
                collapsed.push(' ');
                last_was_whitespace = true;
            }
        } else {
            collapsed.push(c);
            last_was_whitespace = false;
        }
    }
    let trimmed = collapsed.trim().to_string();
    if trimmed.chars().count() > 80 {
        let mut result = String::new();
        let mut count = 0;
        for c in trimmed.chars() {
            if count < 79 {
                result.push(c);
                count += 1;
            }
        }
        result.push('…');
        result
    } else {
        trimmed
    }
}
