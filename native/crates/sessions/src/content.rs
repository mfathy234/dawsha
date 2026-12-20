//! Finds the words of a search inside a session's messages, and the excerpt around the first hit.

use crate::agy_detail::agy_user_text;
use crate::detail::block_text;
use dawsha_agents::scan::Agent;
use dawsha_timeline::transcript::records;
use serde_json::Value;

const NULL: &Value = &Value::Null;
const EXCERPT_BEFORE: usize = 70;
const EXCERPT_AFTER: usize = 180;
const CONTENT_TYPES: [&str; 3] = ["text", "input_text", "output_text"];

fn collapsed(value: &Value, types: &[&str]) -> Option<String> {
    let body = block_text(value, types)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!body.is_empty()).then_some(body)
}

fn pieces_of(agent: Agent, text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    for record in records(text) {
        let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = record.get("payload").unwrap_or(NULL);
        let message = record.get("message").unwrap_or(NULL);
        let content = record.get("content").unwrap_or(NULL);
        let event = kind == "event_msg"
            && matches!(
                payload.get("type").and_then(Value::as_str),
                Some("user_message") | Some("agent_message")
            );
        let response = kind == "response_item"
            && payload.get("type").and_then(Value::as_str) == Some("message");
        let found = match agent {
            Agent::Claude if kind == "user" || kind == "assistant" => {
                collapsed(message.get("content").unwrap_or(NULL), &CONTENT_TYPES)
            }
            Agent::Agy if kind == "USER_INPUT" => content
                .as_str()
                .map(agy_user_text)
                .and_then(|t| collapsed(&Value::String(t), &CONTENT_TYPES)),
            Agent::Agy if kind == "PLANNER_RESPONSE" => collapsed(content, &CONTENT_TYPES),
            Agent::Claude | Agent::Agy => None,
            Agent::Codex if event => {
                collapsed(payload.get("message").unwrap_or(NULL), &CONTENT_TYPES)
            }
            Agent::Codex if response => {
                collapsed(payload.get("content").unwrap_or(NULL), &CONTENT_TYPES)
            }
            Agent::Codex => None,
        };
        pieces.extend(found);
    }
    pieces
}

/// The excerpt around the first piece of a session's messages that holds every word of `query`, or None.
pub fn content_match(agent: Agent, text: &str, query: &str) -> Option<String> {
    let lower_query = query.to_lowercase();
    let words: Vec<&str> = lower_query.split_whitespace().collect();
    let first = *words.first()?;
    pieces_of(agent, text).into_iter().find_map(|piece| {
        let lower = piece.to_lowercase();
        if !words.iter().all(|word| lower.contains(word)) {
            return None;
        }
        let at = lower
            .find(first)
            .map(|byte| lower[..byte].chars().count())
            .unwrap_or(0);
        let chars: Vec<char> = piece.chars().collect();
        let start = at.saturating_sub(EXCERPT_BEFORE);
        let end = (at + EXCERPT_AFTER).min(chars.len());
        Some(chars.get(start..end)?.iter().collect())
    })
}
