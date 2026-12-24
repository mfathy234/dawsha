//! One step of an Antigravity transcript: a planner step carries the answer and its tool calls, and the next steps carry
//! their outputs in order.

use crate::reader::LogReader;
use crate::transcript::{alert, push, stamp};
use crate::{rows, tools, NoticeKind, Turn};
use dawsha_timeline::agy;
use serde_json::Value;
use std::collections::VecDeque;

const LIMIT: &str = "Antigravity reached its usage limit.";
/// Calls remembered while their output has not arrived.
const WAITING_MAX: usize = 200;

#[derive(Debug, Default)]
pub(crate) struct State {
    waiting: VecDeque<String>,
}

pub(crate) fn record(state: &mut LogReader, record: &Value, out: &mut Vec<Turn>) {
    let kind = record["type"].as_str().unwrap_or("");
    state.rows += 1;
    let step = record["step_index"].as_u64().unwrap_or(state.rows);
    let at = record["created_at"]
        .as_str()
        .and_then(dawsha_timeline::transcript::parse_time);
    let before = out.len();
    match kind {
        "USER_INPUT" if record["source"] == "USER_EXPLICIT" => {
            let text = agy::user_text(record["content"].as_str().unwrap_or(""));
            push(out, "user", text);
            if let Some(turn) = out.get_mut(before) {
                turn.id = format!("u{step}");
            }
        }
        "PLANNER_RESPONSE" => planner(state, step, record, out),
        "GENERIC" => output(state, record, out),
        "ERROR_MESSAGE" => failure(record["error"].as_str().unwrap_or(""), at, out),
        _ => {}
    }
    stamp(out, before, at);
}

fn planner(state: &mut LogReader, step: u64, record: &Value, out: &mut Vec<Turn>) {
    let thinking = record["thinking"].as_str().unwrap_or("");
    rows::thought(out, format!("t{step}"), thinking);
    let answer = record["content"].as_str().unwrap_or("");
    push(out, "assistant", answer.to_string());
    for (index, call) in agy::calls(record).iter().enumerate() {
        let id = format!("c{step}.{index}");
        rows::agy_call(out, id.clone(), call, &state.folder);
        state.agy.waiting.push_back(id);
        if state.agy.waiting.len() > WAITING_MAX {
            state.agy.waiting.pop_front();
        }
    }
}

fn output(state: &mut LogReader, record: &Value, out: &mut [Turn]) {
    let Some(id) = state.agy.waiting.pop_front() else {
        return;
    };
    let text = agy::output(record["content"].as_str().unwrap_or(""));
    let failed = record["status"] == "ERROR"
        || text
            .lines()
            .any(|l| l.starts_with("Command failed") || l.starts_with("Encountered error"));
    tools::result(out, Some(&id), text, failed);
}

/// Retried transport errors are noise; a quota error is a limit and says when it resets.
fn failure(message: &str, at: Option<i64>, out: &mut Vec<Turn>) {
    if agy::is_quota(message) {
        let limited = out
            .last()
            .is_some_and(|turn| matches!(turn.notice, Some(NoticeKind::Limit { .. })));
        if !limited {
            let resets_at = agy::reset_ms(message)
                .zip(at)
                .map(|(wait, at)| at.saturating_add(wait));
            alert(out, NoticeKind::Limit { resets_at }, LIMIT, at);
        }
        return;
    }
    if !message.contains("(attempt ") {
        alert(out, NoticeKind::Error, message, at);
    }
}
