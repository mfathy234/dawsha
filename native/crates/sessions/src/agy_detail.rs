//! Antigravity transcripts: what the person typed without the harness wrapper, and the detail the list shows.

use crate::detail::{scaled, SessionDetail};
use dawsha_timeline::transcript::{clean_text, parse_time, records};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// The most of an Antigravity answer kept for the list.
const ANSWER_MAX: usize = 600;
const META_NAMES: [&str; 6] = [
    "ADDITIONAL_METADATA",
    "USER_SETTINGS_CHANGE",
    "SYSTEM_MESSAGE",
    "EPHEMERAL_MESSAGE",
    "CONVERSATION_SUMMARIES",
    "ARTIFACTS",
];

static REQUEST: OnceLock<Option<Regex>> = OnceLock::new();
static META_BLOCKS: OnceLock<Vec<Regex>> = OnceLock::new();

fn request_rule() -> Option<&'static Regex> {
    REQUEST
        .get_or_init(|| Regex::new(r"<USER_REQUEST>\s*([\s\S]*?)\s*</USER_REQUEST>").ok())
        .as_ref()
}

fn meta_rules() -> &'static [Regex] {
    META_BLOCKS.get_or_init(|| {
        META_NAMES
            .iter()
            .filter_map(|name| Regex::new(&format!(r"<{name}>[\s\S]*?</{name}>")).ok())
            .collect()
    })
}

/// What the person typed: the text inside the USER_REQUEST wrapper, or the content without the metadata blocks.
pub fn agy_user_text(content: &str) -> String {
    if let Some(caps) = request_rule().and_then(|re| re.captures(content)) {
        return caps[1].trim().to_string();
    }
    let stripped = meta_rules().iter().fold(content.to_string(), |text, re| {
        re.replace_all(&text, "").into_owned()
    });
    stripped.trim().to_string()
}

/// The first prompt, last answer, model, start and message count of an Antigravity transcript.
pub fn agy_detail(text: &str, scale: f64) -> SessionDetail {
    let mut turns: Vec<(bool, String)> = Vec::new();
    let mut model = None;
    let mut started: Option<i64> = None;
    for record in records(text) {
        if let Some(at) = record
            .get("created_at")
            .and_then(Value::as_str)
            .and_then(parse_time)
        {
            started = Some(started.map_or(at, |s: i64| s.min(at)));
        }
        let kind = record.get("type").and_then(Value::as_str);
        let content = record.get("content").and_then(Value::as_str).unwrap_or("");
        if kind == Some("USER_INPUT")
            && record.get("source").and_then(Value::as_str) == Some("USER_EXPLICIT")
        {
            let body = clean_text(&agy_user_text(content)).trim().to_string();
            if !body.is_empty() {
                turns.push((true, body));
            }
        } else if kind == Some("PLANNER_RESPONSE") {
            if let Some(name) = record
                .get("model")
                .and_then(Value::as_str)
                .filter(|m| !m.is_empty())
            {
                model = Some(name.to_string());
            }
            let body = clean_text(content).trim().to_string();
            if !body.is_empty() {
                turns.push((false, body));
            }
        }
    }
    SessionDetail {
        first_prompt: turns
            .iter()
            .find(|(user, _)| *user)
            .map(|(_, body)| body.clone()),
        last_assistant: turns
            .iter()
            .rev()
            .find(|(user, _)| !*user)
            .map(|(_, body)| body.chars().take(ANSWER_MAX).collect()),
        model,
        started_at: started,
        messages: scaled(turns.len(), scale),
    }
}
