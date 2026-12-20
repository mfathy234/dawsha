//! The detail of a Codex rollout: its first prompt, last answer, model, start and message count.

use crate::detail::{block_text, scaled, SessionDetail};
use dawsha_agents::text::{is_automatic_session, real_prompt, real_reply};
use dawsha_timeline::transcript::{parse_time, records};
use serde_json::Value;

const NULL: &Value = &Value::Null;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Assistant,
}

struct Turn {
    role: Role,
    text: String,
}

fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// Where a rollout's messages come from: its event messages when it has any, else its response items.
fn collect_turns(text: &str) -> (Vec<Turn>, Option<i64>, Option<String>) {
    let mut events = Vec::new();
    let mut items = Vec::new();
    let mut started = None;
    let mut model = None;
    for record in records(text) {
        let payload = record.get("payload").unwrap_or(NULL);
        let kind = str_field(&record, "type");
        if kind == Some("session_meta") {
            started = str_field(payload, "timestamp")
                .and_then(parse_time)
                .or(started);
        }
        if kind == Some("turn_context") {
            if let Some(name) = str_field(payload, "model") {
                model = Some(name.to_string());
            }
        }
        if kind == Some("event_msg") {
            if let Some(message) = str_field(payload, "message") {
                match str_field(payload, "type") {
                    Some("user_message") => events.push(Turn {
                        role: Role::User,
                        text: message.to_string(),
                    }),
                    Some("agent_message") => events.push(Turn {
                        role: Role::Assistant,
                        text: message.to_string(),
                    }),
                    _ => {}
                }
            }
        }
        if kind == Some("response_item") && str_field(payload, "type") == Some("message") {
            let role = match str_field(payload, "role") {
                Some("user") => Some(Role::User),
                Some("assistant") => Some(Role::Assistant),
                _ => None,
            };
            let body = block_text(
                payload.get("content").unwrap_or(NULL),
                &["input_text", "output_text"],
            );
            if let Some(role) = role {
                if !body.trim().is_empty()
                    && (role == Role::Assistant || real_prompt(&body).is_some())
                {
                    items.push(Turn { role, text: body });
                }
            }
        }
    }
    let turns = if events.is_empty() { items } else { events };
    (turns, started, model)
}

/// The detail of a Codex rollout. With `full_prompt`, the first prompt keeps the whole text the person typed.
pub fn codex_detail(text: &str, scale: f64, full_prompt: bool) -> SessionDetail {
    let (turns, started_at, model) = collect_turns(text);
    let mut detail = SessionDetail {
        started_at,
        model,
        ..SessionDetail::default()
    };
    for turn in turns.iter().filter(|t| t.role == Role::User) {
        let Some(prompt) = real_prompt(&turn.text) else {
            continue;
        };
        detail.first_prompt = Some(if full_prompt && !is_automatic_session(Some(&prompt)) {
            turn.text.trim().to_string()
        } else {
            prompt
        });
        break;
    }
    detail.last_assistant = turns
        .iter()
        .rev()
        .filter(|t| t.role == Role::Assistant)
        .find_map(|t| real_reply(&t.text));
    detail.messages = scaled(turns.len(), scale);
    detail
}
