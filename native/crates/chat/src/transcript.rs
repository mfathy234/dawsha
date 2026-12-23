//! Reads Claude and Codex JSONL session files into plain chat turns.

use crate::{tools, Turn};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use std::fs;
use std::io;
use std::path::Path;

/// The line [`read_file`] puts where it left out the middle of a long log.
const CUT_MARK: &str = r#"{"dawshaLogCut":true}"#;
/// The words of the quiet row where part of a long log is not shown.
pub const SHORTENED: &str = "Shortened: part of this long log is not shown here.";

/// Reads the first and last portions of a large transcript using the Electron 8 MiB window.
pub fn read_file(agent: &str, path: &Path, max_bytes: usize) -> io::Result<Vec<Turn>> {
    let bytes = fs::read(path)?;
    let text = if bytes.len() <= max_bytes {
        String::from_utf8_lossy(&bytes).into_owned()
    } else {
        let half = max_bytes / 2;
        let head_end = bytes[..half]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |i| i + 1);
        let tail_start = bytes[bytes.len() - half..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |i| bytes.len() - half + i + 1);
        format!(
            "{}\n{CUT_MARK}\n{}",
            String::from_utf8_lossy(&bytes[..head_end]),
            String::from_utf8_lossy(&bytes[tail_start..])
        )
    };
    Ok(parse(agent, &text))
}

/// Parses supported agent records into user, assistant, and tool turns.
pub fn parse(agent: &str, text: &str) -> Vec<Turn> {
    let mut turns = Vec::new();
    let mut event_messages: Vec<(String, String)> = Vec::new();
    let mut item_messages: Vec<(String, String)> = Vec::new();
    for line in text.lines().filter(|line| line.starts_with('{')) {
        if line == CUT_MARK {
            notice(&mut turns, SHORTENED, String::new());
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if agent == "claude" {
            claude_record(&record, &mut turns);
        } else if agent == "codex" {
            codex_record(&record, &mut turns, &mut event_messages, &mut item_messages);
        }
    }
    turns
}

fn clean(text: String) -> String {
    let mut value = text;
    for tag in [
        "system-reminder",
        "local-command-caveat",
        "local-command-stdout",
        "local-command-stderr",
        "bash-input",
        "bash-stdout",
        "bash-stderr",
        "task-notification",
        "user-prompt-submit-hook",
        "environment_context",
        "ide_opened_file",
        "ide_selection",
        "ide_diagnostics",
        "command-message",
        "user_instructions",
        "INSTRUCTIONS",
    ] {
        let open = format!("<{tag}");
        while let Some(start) = value.find(&open) {
            let end = value[start..]
                .find(&format!("</{tag}>"))
                .map(|offset| start + offset + tag.len() + 3)
                .unwrap_or(value.len());
            cut(&mut value, start, end);
        }
    }
    // Line breaks stay: paragraphs, lists, tables and fences are read from them.
    value
        .replace("\r\n", "\n")
        .trim_matches(['\n', '\r'])
        .trim_end()
        .to_string()
}

/// Takes a tagged block out, leaving one space where it stood inside a line.
fn cut(value: &mut String, start: usize, end: usize) {
    let head = value[..start].trim_end_matches([' ', '\t']).len();
    let tail = value.len() - value[end..].trim_start_matches([' ', '\t']).len();
    let inside = head > 0
        && tail < value.len()
        && !value[..head].ends_with('\n')
        && !value[tail..].starts_with(['\n', '\r']);
    value.replace_range(head..tail, if inside { " " } else { "" });
}

/// The words of the quiet row where the person stopped the agent.
pub const INTERRUPTED: &str = "Stopped";
/// The words of the quiet row where the agent summed up the conversation so far.
pub const COMPACTED: &str = "Conversation compacted";

fn notice(out: &mut Vec<Turn>, text: &str, detail: String) {
    out.push(Turn {
        role: "notice".into(),
        text: text.into(),
        detail,
        ..Turn::default()
    });
}

/// The summary a compaction left belongs to its row, which the boundary record may have written already.
fn compacted(out: &mut Vec<Turn>, summary: &str) {
    match out.last_mut().filter(|turn| turn.text == COMPACTED) {
        Some(row) => row.detail = summary.trim().to_string(),
        None => notice(out, COMPACTED, summary.trim().to_string()),
    }
}

fn push(out: &mut Vec<Turn>, role: &str, text: String) {
    let text = clean(text);
    if !text.trim().is_empty() {
        out.push(Turn {
            role: role.into(),
            text,
            ..Turn::default()
        });
    }
}

fn push_with_images(out: &mut Vec<Turn>, role: &str, text: String, image_data: Vec<Vec<u8>>) {
    let text = clean(text);
    if !text.trim().is_empty() || !image_data.is_empty() {
        out.push(Turn {
            role: role.into(),
            text,
            image_data: image_data.into_iter().map(std::sync::Arc::from).collect(),
            ..Turn::default()
        });
    }
}

fn push_with_path(out: &mut Vec<Turn>, role: &str, text: String, path: std::path::PathBuf) {
    out.push(Turn {
        role: role.into(),
        text: clean(text),
        image_paths: vec![path],
        ..Turn::default()
    });
}

fn inline_images(content: &Value) -> Vec<Vec<u8>> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| {
            let source = part.get("source")?;
            if part.get("type")?.as_str()? != "image" || source.get("type")?.as_str()? != "base64" {
                return None;
            }
            let encoded = source.get("data")?.as_str()?;
            decode_image(encoded)
        })
        .collect()
}

fn data_url_images(content: &Value) -> Vec<Vec<u8>> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| {
            if part.get("type")?.as_str()? != "input_image" {
                return None;
            }
            let url = part.get("image_url")?.as_str()?;
            let (_, encoded) = url.split_once(";base64,")?;
            decode_image(encoded)
        })
        .collect()
}

fn decode_image(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (u64::try_from(bytes.len()).is_ok_and(|length| length <= crate::images::MAX_IMAGE_BYTES)
        && crate::images::image_type(&bytes).is_some())
    .then_some(bytes)
}

fn content_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn claude_record(record: &Value, out: &mut Vec<Turn>) {
    if record.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
    let message = record.get("message").unwrap_or(&Value::Null);
    let content = message.get("content").unwrap_or(&Value::Null);
    if kind == "user" && record.get("isMeta").and_then(Value::as_bool) != Some(true) {
        let text = content_text(content);
        let images = inline_images(content);
        let before = out.len();
        if record.get("isCompactSummary").and_then(Value::as_bool) == Some(true) {
            compacted(out, &text);
        } else if text.trim().starts_with("[Request interrupted") {
            notice(out, INTERRUPTED, String::new());
        } else if !text.trim().starts_with('<') {
            push_with_images(out, "user", text.trim().into(), images);
        } else if !images.is_empty() {
            push_with_images(out, "user", String::new(), images);
        }
        if let (Some(id), Some(turn)) = (
            record.get("uuid").and_then(Value::as_str),
            out.get_mut(before).filter(|turn| turn.role == "user"),
        ) {
            turn.id = id.into();
        }
        stamp(out, before, record);
        if let Some(parts) = content.as_array() {
            for part in parts {
                if part.get("type").and_then(Value::as_str) == Some("tool_result") {
                    let output = content_text(part.get("content").unwrap_or(&Value::Null));
                    let id = part.get("tool_use_id").and_then(Value::as_str);
                    let failed = part.get("is_error").and_then(Value::as_bool) == Some(true);
                    tools::answered(out, id, record.get("toolUseResult"));
                    tools::patched(out, id, record.get("toolUseResult"));
                    if !tools::result(out, id, &output, failed) {
                        push(out, "tool", output);
                    }
                }
            }
        }
    } else if kind == "system"
        && record.get("subtype").and_then(Value::as_str) == Some("compact_boundary")
    {
        let before = out.len();
        notice(out, COMPACTED, String::new());
        stamp(out, before, record);
    } else if kind == "assistant" {
        let before = out.len();
        if let Some(parts) = content.as_array() {
            for part in parts {
                match part.get("type").and_then(Value::as_str) {
                    Some("text") => push(
                        out,
                        "assistant",
                        part.get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    ),
                    Some("tool_use") => tools::claude_call(out, part),
                    _ => {}
                }
            }
        }
        stamp(out, before, record);
    }
}

fn stamp(out: &mut [Turn], from: usize, record: &Value) {
    let at = dawsha_timeline::transcript::record_time(record);
    for turn in out.iter_mut().skip(from) {
        turn.at = at;
    }
}

fn codex_record(
    record: &Value,
    out: &mut Vec<Turn>,
    events: &mut Vec<(String, String)>,
    items: &mut Vec<(String, String)>,
) {
    let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
    let payload = record.get("payload").unwrap_or(&Value::Null);
    let before = out.len();
    if kind == "event_msg" {
        match payload.get("type").and_then(Value::as_str).unwrap_or("") {
            "user_message" | "agent_message" => {
                let role = if payload.get("type").and_then(Value::as_str) == Some("user_message") {
                    "user"
                } else {
                    "assistant"
                };
                say(
                    out,
                    events,
                    items,
                    true,
                    role,
                    payload
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                );
            }
            "item_completed" => codex_item(
                payload.get("item").unwrap_or(&Value::Null),
                out,
                events,
                items,
            ),
            _ => {}
        }
        stamp(out, before, record);
    } else if kind == "response_item"
        && payload.get("type").and_then(Value::as_str) == Some("message")
        && payload.get("role").and_then(Value::as_str) == Some("user")
    {
        let images = data_url_images(payload.get("content").unwrap_or(&Value::Null));
        if let Some(turn) = out.iter_mut().rev().find(|turn| turn.role == "user") {
            turn.image_data
                .extend(images.into_iter().map(std::sync::Arc::from));
        }
    }
}

fn say(
    out: &mut Vec<Turn>,
    events: &mut Vec<(String, String)>,
    items: &mut Vec<(String, String)>,
    event: bool,
    role: &str,
    text: String,
) {
    let key = (role.to_string(), text.trim().to_string());
    if event {
        if let Some(index) = items.iter().position(|item| *item == key) {
            items.remove(index);
            return;
        }
        events.push(key);
    } else {
        if let Some(index) = events.iter().position(|item| *item == key) {
            events.remove(index);
            return;
        }
        items.push(key);
    }
    let before = out.len();
    push(out, role, text);
    if role == "user" {
        let count = out.iter().filter(|turn| turn.role == "user").count();
        if let Some(turn) = out.get_mut(before) {
            turn.id = format!("u{count}");
        }
    }
}

fn codex_item(
    item: &Value,
    out: &mut Vec<Turn>,
    events: &mut Vec<(String, String)>,
    items: &mut Vec<(String, String)>,
) {
    let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "UserMessage" => say(
            out,
            events,
            items,
            false,
            "user",
            content_text(item.get("content").unwrap_or(&Value::Null)),
        ),
        "ImageView" => {
            if let Some(path) = item
                .get("path")
                .and_then(Value::as_str)
                .and_then(image_path)
            {
                push_with_path(out, "tool", "Viewed image".into(), path);
            }
        }
        "Extension" => {
            if item
                .get("kind")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.starts_with("image"))
            {
                if let Some(path) = item
                    .get("savedPath")
                    .and_then(Value::as_str)
                    .and_then(image_path)
                {
                    push_with_path(out, "tool", "Generated image".into(), path);
                }
            }
        }
        "AgentMessage" => say(
            out,
            events,
            items,
            false,
            "assistant",
            content_text(item.get("content").unwrap_or(&Value::Null)),
        ),
        "CommandExecution" => tools::codex_command(out, item),
        "FileChange" => tools::codex_change(out, item),
        _ => {}
    }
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
