//! What a session's transcript says about itself: its first prompt, last answer, model and message count.

use dawsha_agents::scan::Agent;
use dawsha_agents::text::{real_prompt, real_reply};
use dawsha_timeline::transcript::{parse_time, records};
use serde_json::Value;

/// The facts of a transcript the list shows; each is None when the transcript does not hold it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionDetail {
    pub first_prompt: Option<String>,
    pub last_assistant: Option<String>,
    pub model: Option<String>,
    pub started_at: Option<i64>,
    pub messages: usize,
}

const NULL: &Value = &Value::Null;

/// The text of a message's content: a plain string, or the joined text parts of the given types.
pub fn block_text(content: &Value, types: &[&str]) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .map(|part| match part.get("text").and_then(Value::as_str) {
                Some(text) => match part.get("type").and_then(Value::as_str) {
                    None => text,
                    Some(kind) if types.contains(&kind) => text,
                    Some(_) => "",
                },
                None => "",
            })
            .collect(),
        _ => String::new(),
    }
}

/// The model name as the list shows it: a Claude model is reduced to its family (Opus, Sonnet, Haiku, Fable).
pub fn model_label(agent: Agent, model: Option<&str>) -> Option<String> {
    let model = model?;
    if agent != Agent::Claude {
        return Some(model.to_string());
    }
    let lower = model.to_lowercase();
    let family = ["opus", "sonnet", "haiku", "fable"]
        .into_iter()
        .filter_map(|name| lower.find(name).map(|at| (at, name)))
        .min_by_key(|(at, _)| *at);
    Some(match family {
        Some((_, name)) => capitalized(name),
        None => model.to_string(),
    })
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The first prompt, last answer, model, start and message count of a Claude transcript.
pub fn claude_detail(text: &str, scale: f64) -> SessionDetail {
    let mut messages = 0usize;
    let mut detail = SessionDetail::default();
    for record in records(text) {
        let message = record.get("message").unwrap_or(NULL);
        if detail.started_at.is_none() {
            detail.started_at = record
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(parse_time);
        }
        if record.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let kind = record.get("type").and_then(Value::as_str);
        if kind == Some("user") && record.get("isMeta").and_then(Value::as_bool) != Some(true) {
            let Some(prompt) = real_prompt(&block_text(
                message.get("content").unwrap_or(NULL),
                &["text"],
            )) else {
                continue;
            };
            messages += 1;
            detail.first_prompt.get_or_insert(prompt);
        } else if kind == Some("assistant") {
            let raw = block_text(message.get("content").unwrap_or(NULL), &["text"]);
            if raw.trim().is_empty() {
                continue;
            }
            messages += 1;
            if message.get("model").and_then(Value::as_str) == Some("<synthetic>") {
                continue;
            }
            if let Some(reply) = real_reply(&raw) {
                detail.last_assistant = Some(reply);
            }
            if let Some(model) = message.get("model").and_then(Value::as_str) {
                detail.model = Some(model.to_string());
            }
        }
    }
    detail.messages = scaled(messages, scale);
    detail
}

/// A count scaled up from a sample of the file (`scale` is 1 for a whole file).
pub fn scaled(count: usize, scale: f64) -> usize {
    let value = (count as f64 * scale).round();
    if value.is_finite() && value > 0.0 {
        value as usize
    } else {
        0
    }
}
