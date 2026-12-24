//! JSON helpers shared by the timeline parsers: text cleanup, timestamps, and record access.

use chrono::{DateTime, NaiveDateTime};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// Compiles a pattern once. Returns None only when the pattern itself is invalid.
pub(crate) fn compiled(
    slot: &'static OnceLock<Option<Regex>>,
    pattern: &str,
) -> Option<&'static Regex> {
    slot.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

static OSC: OnceLock<Option<Regex>> = OnceLock::new();
static CSI: OnceLock<Option<Regex>> = OnceLock::new();
static CHARSET: OnceLock<Option<Regex>> = OnceLock::new();
static ESCAPE: OnceLock<Option<Regex>> = OnceLock::new();
static CONTROL: OnceLock<Option<Regex>> = OnceLock::new();

fn replace(
    text: String,
    slot: &'static OnceLock<Option<Regex>>,
    pattern: &str,
    with: &str,
) -> String {
    match compiled(slot, pattern) {
        Some(re) => re.replace_all(&text, with).into_owned(),
        None => text,
    }
}

/// Removes terminal escape sequences and control characters, keeping line breaks.
pub fn strip_ansi(text: &str) -> String {
    let text = replace(
        text.to_string(),
        &OSC,
        r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)",
        "",
    );
    let text = replace(text, &CSI, r"\x1b\[[0-9;?<=>]*[ -/]*[@-~]", "");
    let text = replace(text, &CHARSET, r"\x1b[()][A-Za-z0-9]", "");
    let text = replace(text, &ESCAPE, r"\x1b[@-Z\\-_]", "");
    let text = text.replace("\r\n", "\n");
    replace(text, &CONTROL, r"[\x00-\x08\x0b-\x1f\x7f]", "")
}

/// Strips escape sequences and C1 control characters from text.
pub fn clean_text(text: &str) -> String {
    strip_ansi(text)
        .chars()
        .filter(|c| !('\u{80}'..='\u{9f}').contains(c))
        .collect()
}

/// Collapses whitespace, then shortens to `limit` characters with an ellipsis.
pub fn flat(text: &str, limit: usize) -> String {
    let one = clean_text(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if one.chars().count() > limit {
        let head: String = one.chars().take(limit.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        one
    }
}

/// Every JSON object line of a log, skipping lines that are not objects.
pub fn records(text: &str) -> Vec<Value> {
    text.split('\n')
        .filter(|line| line.starts_with('{'))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(Value::is_object)
        .collect()
}

/// Milliseconds since the epoch for an ISO-8601 timestamp, or None when it does not parse.
pub fn parse_time(text: &str) -> Option<i64> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time.timestamp_millis());
    }
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()
        .map(|time| time.and_utc().timestamp_millis())
}

/// The timestamp field of a record, when present and parseable.
pub fn record_time(record: &Value) -> Option<i64> {
    record
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_time)
}

/// The first of `keys` whose value is present and not null.
pub fn present<'a>(record: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .filter_map(|key| record.get(*key))
        .find(|value| !value.is_null())
}

/// The first present string among `keys`, or "" when none is a string.
pub fn first_string<'a>(record: &'a Value, keys: &[&str]) -> &'a str {
    present(record, keys).and_then(Value::as_str).unwrap_or("")
}

/// A JavaScript-style String() of a JSON value.
pub fn to_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The text of a content value: a plain string, or the `text` parts whose type is listed (or untyped).
pub fn block_text(content: &Value, types: &[&str]) -> String {
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    let Some(parts) = content.as_array() else {
        return String::new();
    };
    parts
        .iter()
        .filter_map(|part| {
            let text = part.get("text")?.as_str()?;
            match part.get("type") {
                None => Some(text),
                Some(kind) => Some(if kind.as_str().is_some_and(|name| types.contains(&name)) {
                    text
                } else {
                    ""
                }),
            }
        })
        .collect()
}

static PASTED: OnceLock<Option<Regex>> = OnceLock::new();

/// A message of a Claude Code log as the person sent it: Claude Code marks what was pasted with tags of its own.
pub fn unpasted(text: &str) -> String {
    let marks = r#"</?pasted_content id="[0-9a-fA-F]{1,16}">\n?"#;
    if text.contains("pasted_content") {
        replace(text.to_string(), &PASTED, marks, "")
    } else {
        text.to_string()
    }
}

/// Whether text is something a person typed: not blank and not a tag such as a system reminder.
pub fn is_prompt(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty() && !trimmed.starts_with('<')
}

/// A tool call read from a Codex record: its name and its input.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub name: String,
    pub input: Value,
}

/// The tool call a Codex payload makes, if it is one.
pub fn codex_tool(payload: &Value) -> Option<ToolCall> {
    let kind = payload.get("type").and_then(Value::as_str).unwrap_or("");
    let name_of = || first_string(payload, &["name"]).to_string();
    match kind {
        "function_call" => Some(ToolCall {
            name: name_of(),
            input: parse_json(payload.get("arguments").unwrap_or(&Value::Null)),
        }),
        "custom_tool_call" => Some(ToolCall {
            name: name_of(),
            input: payload.get("input").cloned().unwrap_or(Value::Null),
        }),
        "local_shell_call" => {
            let command = payload
                .get("action")
                .and_then(|action| action.get("command"))
                .cloned()
                .unwrap_or(Value::Null);
            Some(ToolCall {
                name: "shell".into(),
                input: serde_json::json!({ "command": command }),
            })
        }
        _ => None,
    }
}

/// Parses a JSON string value; anything else, or text that is not JSON, is returned as it is.
pub fn parse_json(value: &Value) -> Value {
    match value.as_str() {
        Some(text) => serde_json::from_str::<Value>(text).unwrap_or_else(|_| value.clone()),
        None => value.clone(),
    }
}
