//! What one step of an Antigravity `transcript.jsonl` holds.

use serde_json::{Map, Value};

/// One tool call of a planner step, its arguments decoded.
#[derive(Debug, Clone, PartialEq)]
pub struct AgyCall {
    pub name: String,
    pub args: Map<String, Value>,
}

impl AgyCall {
    /// The argument's text, or "" when it is missing or not a string.
    pub fn text(&self, key: &str) -> &str {
        self.args.get(key).and_then(Value::as_str).unwrap_or("")
    }

    /// The first non-empty text among `keys`.
    pub fn first(&self, keys: &[&str]) -> &str {
        keys.iter()
            .map(|key| self.text(key))
            .find(|text| !text.trim().is_empty())
            .unwrap_or("")
    }

    /// The file the call names, or "".
    pub fn path(&self) -> &str {
        self.first(&["Path", "AbsolutePath", "TargetFile", "File"])
    }

    /// The one line a call is shown as: its summary, command or path.
    pub fn summary(&self) -> &str {
        self.first(&[
            "toolSummary",
            "CommandLine",
            "Path",
            "AbsolutePath",
            "TargetFile",
            "File",
            "Query",
            "Pattern",
            "Url",
            "Prompt",
        ])
    }

    /// The steps of an `update_steps` call, as the to-do items Claude writes.
    pub fn todos(&self) -> Vec<Value> {
        let steps = self.args.get("steps").and_then(Value::as_array);
        steps
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .map(|step| {
                let title = step.get("title").cloned().unwrap_or_default();
                serde_json::json!({
                    "content": title,
                    "activeForm": title,
                    "status": step.get("status").cloned().unwrap_or_default(),
                })
            })
            .collect()
    }
}

/// Arguments arrive with every value JSON-encoded (a quoted string); this gives the plain values back.
fn decode(args: &Value) -> Map<String, Value> {
    let Some(args) = args.as_object() else {
        return Map::new();
    };
    args.iter()
        .map(|(key, value)| {
            let plain = value
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| value.clone());
            (key.clone(), plain)
        })
        .collect()
}

/// The tool calls of a planner step.
pub fn calls(record: &Value) -> Vec<AgyCall> {
    let calls = record.get("tool_calls").and_then(Value::as_array);
    calls
        .into_iter()
        .flatten()
        .filter_map(|call| {
            Some(AgyCall {
                name: call.get("name")?.as_str()?.to_string(),
                args: decode(call.get("args").unwrap_or(&Value::Null)),
            })
        })
        .collect()
}

/// What the person typed: the text inside the request wrapper, or the content without the blocks around it.
pub fn user_text(content: &str) -> String {
    if let Some((_, rest)) = content.split_once("<USER_REQUEST>") {
        if let Some((inside, _)) = rest.split_once("</USER_REQUEST>") {
            return inside.trim().to_string();
        }
    }
    let mut text = content.to_string();
    for tag in [
        "ADDITIONAL_METADATA",
        "USER_SETTINGS_CHANGE",
        "SYSTEM_MESSAGE",
        "EPHEMERAL_MESSAGE",
        "CONVERSATION_SUMMARIES",
        "ARTIFACTS",
    ] {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        while let Some(start) = text.find(&open) {
            let Some(length) = text[start..].find(&close) else {
                break;
            };
            text.replace_range(start..start + length + close.len(), "");
        }
    }
    text.trim().to_string()
}

/// A tool's own printout, without the two timestamp lines every output starts with.
pub fn output(content: &str) -> &str {
    let mut rest = content;
    while rest.starts_with("Created At:") || rest.starts_with("Completed At:") {
        rest = rest.split_once('\n').map_or("", |(_, after)| after);
    }
    rest.trim()
}

/// A quota error: "RESOURCE_EXHAUSTED (code 429) ... Resets in 167h11m39s".
pub fn is_quota(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "resource_exhausted",
        "(code 429)",
        "quota exhausted",
        "quota exceeded",
    ]
    .iter()
    .any(|words| lower.contains(words))
}

/// Milliseconds from "Resets in 167h11m39s"; `None` when there is no such text.
pub fn reset_ms(message: &str) -> Option<i64> {
    let lower = message.to_ascii_lowercase();
    let (_, after) = lower
        .split_once("resets in ")
        .or_else(|| lower.split_once("reset in "))?;
    let (mut total, mut number) = (0_i64, 0_i64);
    for c in after.chars() {
        let unit = match c {
            '0'..='9' => {
                number = number
                    .saturating_mul(10)
                    .saturating_add(i64::from(c as u8 - b'0'));
                continue;
            }
            'd' => 86_400_000,
            'h' => 3_600_000,
            'm' => 60_000,
            's' => 1_000,
            ' ' => continue,
            _ => break,
        };
        total = total.saturating_add(number.saturating_mul(unit));
        number = 0;
    }
    (total > 0).then_some(total)
}
