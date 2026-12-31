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

/// Whether a session file is a copy that ran without a window: a fork of another conversation whose newest records
/// come from a hidden process. Such a copy answers one side question and is not a session to go back to.
pub fn is_headless_copy(head: &str, tail: &str) -> bool {
    let forked = head
        .lines()
        .take(40)
        .any(|line| line.contains(r#""type":"derived-from""#) && line.contains(r#""via":"fork""#));
    let newest = tail
        .lines()
        .rev()
        .find(|line| line.contains(r#""entrypoint":""#));
    forked && newest.is_some_and(|line| line.contains(r#""entrypoint":"sdk-cli""#))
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

    let text = dawsha_timeline::transcript::unpasted(&raw_text?);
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
pub fn tidy(text: &str) -> String {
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

/// A session's name and where it came from, with the first real prompt, as the resume list shows them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TitleInfo {
    /// The name as written: the user's own title, Claude's generated one, or the first prompt.
    pub name: Option<String>,
    /// `user`, `ai` or `prompt`; None when the file names nothing.
    pub name_source: Option<&'static str>,
    /// The first prompt a person typed, when the head of the file has one.
    pub first_prompt: Option<String>,
}

/// The name and prompt metadata of a session from the head and tail of its file. A title the user set wins,
/// then the one Claude generated, then the first real prompt.
pub fn title_info(head: &str, tail: &str) -> TitleInfo {
    let head_records = records(head);
    let mut custom: Option<String> = None;
    let mut generated: Option<String> = None;
    for record in head_records.iter().chain(records(tail).iter()) {
        if let Some(text) = string_field(record, "custom-title", "customTitle") {
            custom = Some(text);
        }
        if let Some(text) = string_field(record, "ai-title", "aiTitle") {
            generated = Some(text);
        }
    }
    let first_prompt = head_records.iter().find_map(prompt_text);
    let custom = custom
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    let generated = generated
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty());
    let (name, name_source) = match (custom, generated, first_prompt.clone()) {
        (Some(text), _, _) => (Some(text), Some("user")),
        (None, Some(text), _) => (Some(text), Some("ai")),
        (None, None, Some(prompt)) => (Some(prompt), Some("prompt")),
        (None, None, None) => (None, None),
    };
    TitleInfo {
        name,
        name_source,
        first_prompt,
    }
}

fn records(text: &str) -> Vec<Value> {
    dawsha_timeline::transcript::records(text)
}

fn string_field(record: &Value, kind: &str, key: &str) -> Option<String> {
    if record.get("type").and_then(Value::as_str) != Some(kind) {
        return None;
    }
    record.get(key).and_then(Value::as_str).map(str::to_string)
}

/// The first prompt of a user record: the text as typed, or the automatic-session label for those.
fn prompt_text(record: &Value) -> Option<String> {
    if record.get("type").and_then(Value::as_str) != Some("user") {
        return None;
    }
    if record.get("isMeta").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let content = record.get("message").and_then(|m| m.get("content"));
    let raw = match content {
        Some(Value::String(text)) => text.as_str(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .find(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .and_then(|b| b.get("text").and_then(Value::as_str))
            .unwrap_or(""),
        _ => "",
    };
    let text = dawsha_timeline::transcript::unpasted(raw);
    let text = text.trim();
    if text.is_empty() || text.starts_with('<') {
        return None;
    }
    let real = crate::text::real_prompt(text)?;
    if crate::text::is_automatic_session(Some(&real)) {
        Some(real)
    } else {
        Some(text.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::is_headless_copy;

    #[test]
    fn only_a_fork_that_ran_hidden_is_a_copy() {
        let fork = r#"{"type":"derived-from","sessions":[{"id":"a","via":"fork"}]}"#;
        let hidden = r#"{"type":"assistant","entrypoint":"sdk-cli"}"#;
        let shown = r#"{"type":"assistant","entrypoint":"cli"}"#;
        assert!(is_headless_copy(fork, &format!("{shown}\n{hidden}")));
        assert!(!is_headless_copy(fork, &format!("{hidden}\n{shown}")));
        assert!(!is_headless_copy("", hidden));
    }
}
