//! Reads the small amount of worker transcript data shown in the In this chat panel.

use crate::workers::AgentKind;
use serde_json::Value;

/// The state shown for a linked worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerState {
    /// The worker process is alive and its log has no finished turn.
    Running,
    /// The worker log reports a finished turn.
    Done,
    /// The process ended before the log reported a finished turn.
    Stopped,
    /// The worker log reports an error.
    Failed,
}

/// The transcript details displayed for a linked worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerRow {
    /// Worker session id.
    pub id: String,
    /// Agent name displayed in the row.
    pub agent: AgentKind,
    /// The worker's folder name.
    pub title: String,
    /// Model reported by its log, when known.
    pub model: String,
    /// Current or final state.
    pub state: WorkerState,
    /// Session start in Unix milliseconds.
    pub started_at_ms: i64,
    /// Session end in Unix milliseconds, zero while running.
    pub ended_at_ms: i64,
    /// Output token count reported by the log.
    pub tokens: u64,
    /// Last tool activity.
    pub activity: String,
    /// Recent tool activities in log order.
    pub recent: Vec<String>,
    /// Final response or error, when reported.
    pub result: String,
}

/// Incremental parser for one worker transcript.
#[derive(Clone, Debug)]
pub struct WorkerLogParser {
    agent: AgentKind,
    parsed: WorkerParse,
}

impl WorkerLogParser {
    /// Starts an empty parser for one worker agent.
    pub fn new(agent: AgentKind) -> Self {
        Self {
            agent,
            parsed: WorkerParse::default(),
        }
    }

    /// Feeds complete transcript records into the retained parser state.
    pub fn feed(&mut self, text: &str) {
        for line in text.lines() {
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let at = record
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(dawsha_timeline::transcript::parse_time)
                .unwrap_or(0);
            self.parsed.last_at = self.parsed.last_at.max(at);
            if self.parsed.first_at == 0 && at > 0 {
                self.parsed.first_at = at;
            }
            match self.agent {
                AgentKind::Claude => read_claude(&mut self.parsed, &record, at),
                AgentKind::Codex => read_codex(&mut self.parsed, &record, at),
            }
        }
    }

    /// The first valid timestamp read from the transcript, or zero when absent.
    pub fn first_time(&self) -> i64 {
        self.parsed.first_at
    }

    /// The newest valid timestamp read from the transcript, or zero when absent.
    pub fn last_time(&self) -> i64 {
        self.parsed.last_at
    }

    /// Builds the current row using process liveness for an unfinished turn.
    pub fn row(&self, id: &str, cwd: &str, started_at_ms: i64, process_alive: bool) -> WorkerRow {
        worker_row(
            self.agent,
            id,
            cwd,
            started_at_ms,
            &self.parsed,
            process_alive,
        )
    }
}

/// Parses a worker log and applies the process liveness rule for unfinished turns.
pub fn parse_worker_log(
    agent: AgentKind,
    id: &str,
    cwd: &str,
    started_at_ms: i64,
    text: &str,
    process_alive: bool,
) -> WorkerRow {
    let mut parser = WorkerLogParser::new(agent);
    parser.feed(text);
    worker_row(agent, id, cwd, started_at_ms, &parser.parsed, process_alive)
}

fn worker_row(
    agent: AgentKind,
    id: &str,
    cwd: &str,
    started_at_ms: i64,
    parsed: &WorkerParse,
    process_alive: bool,
) -> WorkerRow {
    let state = if parsed.failure {
        WorkerState::Failed
    } else if parsed.interrupted {
        WorkerState::Stopped
    } else if parsed.finished_at > 0 {
        WorkerState::Done
    } else if process_alive {
        WorkerState::Running
    } else {
        WorkerState::Stopped
    };
    WorkerRow {
        id: id.to_string(),
        agent,
        title: folder_name(cwd),
        model: parsed.model.clone(),
        state,
        started_at_ms,
        ended_at_ms: if state == WorkerState::Running {
            0
        } else if parsed.finished_at > 0 {
            parsed.finished_at
        } else {
            parsed.last_at
        },
        tokens: parsed.tokens,
        activity: parsed
            .activities
            .last()
            .map_or_else(String::new, |activity| activity.clone()),
        recent: parsed.activities.clone(),
        result: if state == WorkerState::Running {
            String::new()
        } else {
            parsed.result.clone()
        },
    }
}

/// Finds worker session ids only inside tool results written by the parent session.
pub fn printed_ids_from_tool_results(agent: AgentKind, text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in text.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let texts = match agent {
            AgentKind::Claude => {
                if record.get("type").and_then(Value::as_str) != Some("user") {
                    continue;
                }
                record
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|part| part.get("type").and_then(Value::as_str) == Some("tool_result"))
                    .flat_map(|part| text_values(part.get("content")))
                    .collect::<Vec<_>>()
            }
            AgentKind::Codex => {
                let payload = record.get("payload");
                if record.get("type").and_then(Value::as_str) != Some("response_item")
                    || !payload
                        .and_then(|value| value.get("type"))
                        .and_then(Value::as_str)
                        .is_some_and(|kind| {
                            kind == "function_call_output" || kind == "custom_tool_call_output"
                        })
                {
                    continue;
                }
                text_values(payload.and_then(|value| value.get("output")))
            }
        };
        for value in texts {
            for id in crate::workers::printed_session_ids(&value) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
                if ids.len() >= 100 {
                    return ids;
                }
            }
        }
    }
    ids
}

fn text_values(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str).map(str::to_string))
            .collect(),
        Some(Value::Object(object)) => match object
            .get("output")
            .or_else(|| object.get("content"))
            .and_then(Value::as_str)
        {
            Some(text) => vec![text.to_string()],
            None => Vec::new(),
        },
        _ => Vec::new(),
    }
}

#[derive(Clone, Debug, Default)]
struct WorkerParse {
    model: String,
    activities: Vec<String>,
    tokens: u64,
    claude_tokens: std::collections::HashMap<String, u64>,
    last_at: i64,
    first_at: i64,
    finished_at: i64,
    result: String,
    failure: bool,
    /// The person stopped the last turn.
    interrupted: bool,
}

/// A new message after an end means the worker was asked again; the stop marker means it was cut off.
fn claude_prompt(parsed: &mut WorkerParse, record: &Value, at: i64) {
    let content = record.pointer("/message/content");
    let text = content
        .and_then(Value::as_str)
        .or_else(|| content?.pointer("/0/text")?.as_str());
    let Some(text) = text else {
        return;
    };
    parsed.interrupted = text.starts_with("[Request interrupted");
    parsed.finished_at = if parsed.interrupted { at } else { 0 };
}

fn read_claude(parsed: &mut WorkerParse, record: &Value, at: i64) {
    let kind = record.get("type").and_then(Value::as_str);
    if kind == Some("user") && record.get("isMeta").and_then(Value::as_bool) != Some(true) {
        claude_prompt(parsed, record, at);
        return;
    }
    if kind != Some("assistant") {
        return;
    }
    parsed.failure |= record.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true);
    let Some(message) = record.get("message") else {
        return;
    };
    if let Some(name) = message.get("model").and_then(Value::as_str) {
        if !name.starts_with('<') {
            parsed.model = name.to_string();
        }
    }
    if let Some(count) = message
        .pointer("/usage/output_tokens")
        .and_then(Value::as_u64)
    {
        let key = message
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("anonymous-{}", parsed.claude_tokens.len()));
        parsed.claude_tokens.insert(key, count);
        parsed.tokens = parsed
            .claude_tokens
            .values()
            .copied()
            .fold(0u64, u64::saturating_add);
    }
    if message.get("stop_reason").and_then(Value::as_str) == Some("end_turn") {
        parsed.finished_at = at;
    }
    if let Some(parts) = message.get("content").and_then(Value::as_array) {
        for part in parts {
            if part.get("type").and_then(Value::as_str) == Some("tool_use") {
                if let Some(name) = part.get("name").and_then(Value::as_str) {
                    append_activity(&mut parsed.activities, name);
                }
            } else if part.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(text) = part
                    .get("text")
                    .and_then(Value::as_str)
                    .filter(|text| !text.trim().is_empty())
                {
                    parsed.result = text.to_string();
                }
            }
        }
    }
}

fn read_codex(parsed: &mut WorkerParse, record: &Value, at: i64) {
    let Some(payload) = record.get("payload") else {
        return;
    };
    match record.get("type").and_then(Value::as_str) {
        Some("turn_context") => {
            if let Some(name) = payload.get("model").and_then(Value::as_str) {
                parsed.model = name.to_string();
            }
        }
        Some("response_item") => {
            if let Some(name) = payload.get("name").and_then(Value::as_str) {
                append_activity(&mut parsed.activities, name);
            }
        }
        Some("event_msg") => match payload.get("type").and_then(Value::as_str) {
            Some("task_complete") => {
                parsed.finished_at = at;
                parsed.interrupted = false;
                if let Some(message) = payload.get("last_agent_message").and_then(Value::as_str) {
                    parsed.result = message.to_string();
                }
            }
            Some("task_started") => {
                parsed.finished_at = 0;
                parsed.interrupted = false;
            }
            Some("turn_aborted") => {
                parsed.finished_at = at;
                parsed.interrupted = true;
            }
            Some("error") => {
                parsed.failure = true;
                parsed.finished_at = at;
                if let Some(message) = payload.get("message").and_then(Value::as_str) {
                    parsed.result = message.to_string();
                }
            }
            Some("token_count") => {
                if let Some(count) = payload
                    .pointer("/info/total_token_usage/output_tokens")
                    .and_then(Value::as_u64)
                {
                    parsed.tokens = count;
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn append_activity(activities: &mut Vec<String>, value: &str) {
    if activities.last().is_some_and(|last| last == value) {
        return;
    }
    activities.push(value.to_string());
    if activities.len() > 12 {
        activities.remove(0);
    }
}

fn folder_name(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .map_or(path, |value| value)
        .to_string()
}
