//! Reads saved Claude and Codex session files into transcript entries, leaving out tool results, meta lines and sub-agent chatter.

use crate::transcript::{clean_text, flat, Entry, ParsedSession, Speaker, TOOL_ARG_MAX};
use chrono::DateTime;
use dawsha_timeline::transcript::unpasted;
use serde_json::{json, Map, Value};

const TOOL_NAME_MAX: usize = 60;
const TITLE_MAX: usize = 120;
const ARG_KEYS: [&str; 11] = [
    "command",
    "cmd",
    "file_path",
    "path",
    "notebook_path",
    "pattern",
    "url",
    "query",
    "description",
    "prompt",
    "input",
];

type Json = Map<String, Value>;

/// The JSON objects of a session file, one per line; lines that are not objects are skipped.
fn records(text: &str) -> Vec<Json> {
    text.split('\n')
        .filter(|line| line.starts_with('{'))
        .filter_map(|line| match serde_json::from_str::<Value>(line) {
            Ok(Value::Object(map)) => Some(map),
            _ => None,
        })
        .collect()
}

fn as_time(value: Option<&Value>) -> Option<i64> {
    DateTime::parse_from_rfc3339(value?.as_str()?)
        .ok()
        .map(|at| at.timestamp_millis())
}

#[derive(Default)]
struct Span {
    started: Option<i64>,
    ended: Option<i64>,
}

impl Span {
    fn note(&mut self, at: Option<i64>) {
        let Some(at) = at else {
            return;
        };
        self.started = Some(self.started.map_or(at, |first| first.min(at)));
        self.ended = Some(self.ended.map_or(at, |last| last.max(at)));
    }
}

/// The text of a message's content: a plain string, or the text parts whose type is one of `types`.
fn block_text(content: Option<&Value>, types: &[&str]) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts.iter().map(|part| part_text(part, types)).collect(),
        _ => String::new(),
    }
}

fn part_text(part: &Value, types: &[&str]) -> String {
    let Some(text) = part
        .as_object()
        .and_then(|object| object.get("text"))
        .and_then(Value::as_str)
    else {
        return String::new();
    };
    match part.get("type") {
        None => text.to_string(),
        Some(kind) if kind.as_str().is_some_and(|kind| types.contains(&kind)) => text.to_string(),
        Some(_) => String::new(),
    }
}

/// A prompt is text that is not empty and does not start with a tag, such as injected context.
fn is_prompt(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty() && !trimmed.starts_with('<')
}

fn say(entries: &mut Vec<Entry>, speaker: Speaker, text: &str) {
    let body = clean_text(text).trim().to_string();
    if body.is_empty() {
        return;
    }
    entries.push(match speaker {
        Speaker::User => Entry::User(body),
        Speaker::Assistant => Entry::Assistant(body),
    });
}

fn push_tool(entries: &mut Vec<Entry>, name: Option<&str>, input: Option<&Value>) {
    let label = match name {
        Some(name) if !name.is_empty() => name,
        _ => "tool",
    };
    entries.push(Entry::Tool {
        name: flat(label, TOOL_NAME_MAX),
        arg: tool_arg(input),
    });
}

/// The most telling part of a tool's input, in one line: a command, a path, a pattern, or else the input as JSON.
pub fn tool_arg(input: Option<&Value>) -> String {
    match input {
        Some(Value::String(text)) => flat(text, TOOL_ARG_MAX),
        Some(Value::Array(items)) => flat(&join_values(items), TOOL_ARG_MAX),
        Some(Value::Object(object)) => object_arg(object),
        _ => String::new(),
    }
}

fn object_arg(object: &Json) -> String {
    for key in ARG_KEYS {
        match object.get(key) {
            Some(Value::String(text)) if !text.trim().is_empty() => {
                return flat(text, TOOL_ARG_MAX);
            }
            Some(Value::Array(items)) if !items.is_empty() => {
                return flat(&join_values(items), TOOL_ARG_MAX);
            }
            _ => {}
        }
    }
    if object.is_empty() {
        String::new()
    } else {
        flat(&Value::Object(object.clone()).to_string(), TOOL_ARG_MAX)
    }
}

fn join_values(items: &[Value]) -> String {
    items
        .iter()
        .map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn assistant_parts(entries: &mut Vec<Entry>, content: Option<&Value>) {
    match content {
        Some(Value::String(text)) => say(entries, Speaker::Assistant, text),
        Some(Value::Array(parts)) => {
            for part in parts {
                match part.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            say(entries, Speaker::Assistant, text);
                        }
                    }
                    Some("tool_use") => push_tool(
                        entries,
                        part.get("name").and_then(Value::as_str),
                        part.get("input"),
                    ),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Reads a Claude Code session: prompts, replies and tool calls in order, with the title, model and time span.
/// Results, meta lines, sidechain (sub-agent) lines and the synthetic model are left out.
pub fn parse_claude_session(text: &str) -> ParsedSession {
    let mut session = ParsedSession::default();
    let mut span = Span::default();
    let mut custom: Option<String> = None;
    let mut generated: Option<String> = None;
    let empty = Map::new();
    for record in records(text) {
        span.note(as_time(record.get("timestamp")));
        let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
        let title_of = |key: &str| record.get(key).and_then(Value::as_str).map(str::to_string);
        if kind == "custom-title" {
            custom = title_of("customTitle");
        }
        if kind == "ai-title" {
            generated = title_of("aiTitle");
        }
        if record.get("isSidechain") == Some(&Value::Bool(true)) {
            continue;
        }
        let message = record
            .get("message")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        match kind {
            "user" if record.get("isMeta") != Some(&Value::Bool(true)) => {
                let prompt = unpasted(&block_text(message.get("content"), &["text"]));
                if is_prompt(&prompt) {
                    say(&mut session.entries, Speaker::User, &prompt);
                }
            }
            "assistant" => {
                if let Some(model) = message.get("model").and_then(Value::as_str) {
                    if model != "<synthetic>" {
                        session.model = Some(model.to_string());
                    }
                }
                assistant_parts(&mut session.entries, message.get("content"));
            }
            _ => {}
        }
    }
    let title = custom
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .or_else(|| {
            generated
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty())
        });
    session.title = title.map(|title| flat(title, TITLE_MAX));
    session.started_at = span.started;
    session.ended_at = span.ended;
    session
}

/// A Codex argument string parsed as JSON when it is one; otherwise the text itself.
fn parse_json(value: Option<&Value>) -> Option<Value> {
    match value {
        Some(Value::String(text)) => {
            Some(serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.clone())))
        }
        other => other.cloned(),
    }
}

/// The name and input of a Codex tool call, or None when the payload is not one.
fn codex_tool(payload: &Json) -> Option<(Option<String>, Option<Value>)> {
    let kind = payload.get("type").and_then(Value::as_str)?;
    let name = payload
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string);
    match kind {
        "function_call" => Some((name, parse_json(payload.get("arguments")))),
        "custom_tool_call" => Some((name, payload.get("input").cloned())),
        "local_shell_call" => {
            let command = payload
                .get("action")
                .and_then(Value::as_object)
                .and_then(|action| action.get("command"))
                .cloned()
                .unwrap_or(Value::Null);
            Some((
                Some("shell".to_string()),
                Some(json!({ "command": command })),
            ))
        }
        _ => None,
    }
}

/// Reads a Codex rollout: event messages carry the text when present, response items carry the tool calls.
pub fn parse_codex_session(text: &str) -> ParsedSession {
    let all = records(text);
    let empty = Map::new();
    let has_events = all.iter().any(|record| {
        record.get("type").and_then(Value::as_str) == Some("event_msg")
            && record
                .get("payload")
                .and_then(Value::as_object)
                .and_then(|payload| payload.get("type"))
                .and_then(Value::as_str)
                .is_some_and(|kind| kind == "user_message" || kind == "agent_message")
    });
    let mut session = ParsedSession::default();
    let mut span = Span::default();
    for record in &all {
        let payload = record
            .get("payload")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
        span.note(as_time(record.get("timestamp")));
        if kind == "session_meta" {
            span.note(as_time(payload.get("timestamp")));
        }
        if kind == "turn_context" {
            if let Some(model) = payload.get("model").and_then(Value::as_str) {
                session.model = Some(model.to_string());
            }
        }
        if kind == "event_msg" && has_events {
            event_message(&mut session.entries, payload);
        }
        if kind != "response_item" {
            continue;
        }
        if payload.get("type").and_then(Value::as_str) == Some("message") && !has_events {
            response_message(&mut session.entries, payload);
        }
        if let Some((name, input)) = codex_tool(payload) {
            push_tool(&mut session.entries, name.as_deref(), input.as_ref());
        }
    }
    session.started_at = span.started;
    session.ended_at = span.ended;
    session
}

fn event_message(entries: &mut Vec<Entry>, payload: &Json) {
    let Some(message) = payload.get("message").and_then(Value::as_str) else {
        return;
    };
    match payload.get("type").and_then(Value::as_str) {
        Some("user_message") if is_prompt(message) => say(entries, Speaker::User, message),
        Some("agent_message") => say(entries, Speaker::Assistant, message),
        _ => {}
    }
}

fn response_message(entries: &mut Vec<Entry>, payload: &Json) {
    let speaker = match payload.get("role").and_then(Value::as_str) {
        Some("user") => Speaker::User,
        Some("assistant") => Speaker::Assistant,
        _ => return,
    };
    let body = block_text(payload.get("content"), &["input_text", "output_text"]);
    if speaker == Speaker::Assistant || is_prompt(&body) {
        say(entries, speaker, &body);
    }
}
