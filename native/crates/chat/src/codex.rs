//! One record of a Codex rollout.

use crate::reader::LogReader;
use crate::transcript::{
    alert, clean, content_text, decode_image, notice, push, stamp, INTERRUPTED,
};
use crate::{rows, tools, NoticeKind, Turn};
use serde_json::Value;

const CODEX_LIMIT: &str = "Codex reached its usage limit.";
/// Messages waiting for their twin that are remembered.
const UNMATCHED_MAX: usize = 6;

#[derive(Debug, Default)]
pub(crate) struct State {
    events: Vec<(String, String)>,
    items: Vec<(String, String)>,
    users: usize,
    limit_hit: bool,
}

pub(crate) fn record(state: &mut LogReader, record: &Value, out: &mut Vec<Turn>) {
    let kind = record["type"].as_str().unwrap_or("");
    let payload = record.get("payload").unwrap_or(&Value::Null);
    let at = dawsha_timeline::transcript::record_time(record);
    let before = out.len();
    if kind == "event_msg" {
        event(state, payload, at, out);
        stamp(out, before, at);
    } else if kind == "response_item" && payload["type"] == "message" && payload["role"] == "user" {
        let images = data_url_images(&payload["content"]);
        if let Some(turn) = out.iter_mut().rev().find(|turn| turn.role == "user") {
            turn.image_data
                .extend(images.into_iter().map(std::sync::Arc::from));
        }
    }
}

fn event(state: &mut LogReader, payload: &Value, at: Option<i64>, out: &mut Vec<Turn>) {
    let message = payload["message"].as_str().unwrap_or("");
    match payload["type"].as_str().unwrap_or("") {
        "user_message" => say(&mut state.codex, out, true, "user", message.into()),
        "agent_message" => say(&mut state.codex, out, true, "assistant", message.into()),
        "item_completed" => item(state, &payload["item"], out),
        "turn_aborted" => notice(out, INTERRUPTED, String::new()),
        "error" => failure(out, message, at),
        "token_count" => limits(&mut state.codex, payload, at, out),
        _ => {}
    }
}

fn failure(out: &mut Vec<Turn>, message: &str, at: Option<i64>) {
    let lower = message.to_ascii_lowercase();
    let limit = ["usage limit", "rate limit", "hit your limit"]
        .iter()
        .any(|words| lower.contains(words));
    let kind = if limit {
        NoticeKind::Limit { resets_at: None }
    } else {
        NoticeKind::Error
    };
    alert(out, kind, message, at);
}

/// A full window says the limit is reached, once until it has room again.
fn limits(state: &mut State, payload: &Value, at: Option<i64>, out: &mut Vec<Turn>) {
    let full = ["primary", "secondary"]
        .iter()
        .map(|slot| &payload["rate_limits"][slot])
        .find(|window| window["used_percent"].as_f64().is_some_and(|p| p >= 100.0));
    if let Some(window) = full.filter(|_| !state.limit_hit) {
        let resets_at = window["resets_at"]
            .as_i64()
            .map(|seconds| seconds.saturating_mul(1000));
        alert(out, NoticeKind::Limit { resets_at }, CODEX_LIMIT, at);
    }
    state.limit_hit = full.is_some();
}

/// One message can arrive as an event and as an item. The second is its twin and is skipped.
fn say(state: &mut State, out: &mut Vec<Turn>, event: bool, role: &str, text: String) {
    let key = (role.to_string(), text.trim().to_string());
    let (own, other) = if event {
        (&mut state.events, &mut state.items)
    } else {
        (&mut state.items, &mut state.events)
    };
    if let Some(index) = other.iter().position(|item| *item == key) {
        other.remove(index);
        return;
    }
    own.push(key);
    if own.len() > UNMATCHED_MAX {
        own.remove(0);
    }
    if clean(text.clone()).trim().is_empty() {
        return;
    }
    push(out, role, text);
    if role == "user" {
        state.users += 1;
        if let Some(turn) = out.last_mut() {
            turn.id = format!("u{}", state.users);
        }
    }
}

fn item(state: &mut LogReader, item: &Value, out: &mut Vec<Turn>) {
    match item["type"].as_str().unwrap_or("") {
        "UserMessage" => {
            let text = content_text(&item["content"]);
            say(&mut state.codex, out, false, "user", text);
        }
        "AgentMessage" => {
            let text = content_text(&item["content"]);
            say(&mut state.codex, out, false, "assistant", text);
        }
        "ImageView" => picture(out, "Viewed image", item["path"].as_str()),
        "Extension"
            if item["kind"]
                .as_str()
                .is_some_and(|k| k.starts_with("image")) =>
        {
            picture(out, "Generated image", item["savedPath"].as_str());
        }
        "CommandExecution" => tools::codex_command(out, item, &state.folder),
        "FileChange" => tools::codex_change(out, item),
        "McpToolCall" => {
            state.rows += 1;
            rows::codex_mcp(out, item, format!("mcp:{}", state.rows));
        }
        "Reasoning" => {
            state.rows += 1;
            rows::thought(out, format!("th:{}", state.rows), &reasoning(item));
        }
        _ => {}
    }
}

/// The summary parts of a reasoning item, or its content when there is no summary.
fn reasoning(item: &Value) -> String {
    let parts = |value: &Value| {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| part.as_str().or_else(|| part["text"].as_str()))
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let summary = parts(&item["summary"]);
    if summary.is_empty() {
        parts(&item["content"])
    } else {
        summary
    }
}

fn picture(out: &mut Vec<Turn>, words: &str, path: Option<&str>) {
    let Some(path) = path.and_then(image_path) else {
        return;
    };
    out.push(Turn {
        role: "tool".into(),
        text: words.into(),
        image_paths: vec![path],
        ..Turn::default()
    });
}

fn image_path(value: &str) -> Option<std::path::PathBuf> {
    let path = value.strip_prefix("file://").unwrap_or(value);
    let path = if path.as_bytes().first() == Some(&b'/') && path.as_bytes().get(2) == Some(&b':') {
        path.get(1..)?
    } else {
        path
    };
    let path = std::path::PathBuf::from(path);
    path.is_absolute().then_some(path)
}

fn data_url_images(content: &Value) -> Vec<Vec<u8>> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| {
            if part["type"] != "input_image" {
                return None;
            }
            let (_, encoded) = part["image_url"].as_str()?.split_once(";base64,")?;
            decode_image(encoded)
        })
        .collect()
}
