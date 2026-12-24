//! Turns Claude Code and Codex log records into timeline events. The parser keeps its state between pieces of a log,
//! because a tool result can arrive in a later piece than the call that made it.

use crate::outcome::{codex_output, Outcome};
use crate::test_run::{is_test_command, parse_test_counts, test_summary};
use crate::timeline::{read_text, EditStatus, TimelineEvent, TimelineKind};
use crate::tool::{classify_tool, tool_changes, Tool};
use crate::transcript::{
    block_text, clean_text, codex_tool, first_string, flat, is_prompt, record_time, records,
    unpasted,
};
use serde_json::Value;
use std::collections::HashMap;

/// Longest prompt kept on the timeline, in characters.
pub const PROMPT_MAX: usize = 500;
/// Longest reply kept on the timeline, in characters.
pub const REPLY_MAX: usize = 220;
const ERROR_MAX: usize = 200;
const COMMAND_MAX: usize = 160;

/// The agent whose log format a parser reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineAgent {
    Claude,
    Codex,
}

/// Where a tool call's events sit in the draft list, so its result can update them.
struct Pending {
    first: usize,
    count: usize,
    is_edit: bool,
}

#[derive(Default)]
struct Builder {
    drafts: Vec<TimelineEvent>,
    pending: HashMap<String, Pending>,
}

fn first_line(output: &str) -> String {
    clean_text(output)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| flat(line, ERROR_MAX))
        .unwrap_or_default()
}

/// Added and removed line counts of a structured patch hunk list.
fn patch_counts(hunks: &[Value]) -> (u64, u64) {
    let mut added = 0u64;
    let mut removed = 0u64;
    for line in hunks
        .iter()
        .filter_map(|hunk| hunk.get("lines").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
    {
        if line.starts_with('+') {
            added = added.saturating_add(1);
        } else if line.starts_with('-') {
            removed = removed.saturating_add(1);
        }
    }
    (added, removed)
}

impl Builder {
    fn push(&mut self, event: TimelineEvent) -> usize {
        self.drafts.push(event);
        self.drafts.len() - 1
    }

    fn note(&mut self, at: Option<i64>, kind: TimelineKind, text: &str) {
        let Some(at) = at else { return };
        let body = clean_text(text)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !body.is_empty() {
            self.push(TimelineEvent::new(at, kind, body));
        }
    }

    fn call(&mut self, at: Option<i64>, call_id: &str, name: &str, input: &Value) {
        let Some(at) = at else { return };
        let Some(tool) = classify_tool(name, input) else {
            return;
        };
        let first = self.drafts.len();
        match &tool {
            Tool::Read { paths } => {
                let mut event = TimelineEvent::new(at, TimelineKind::Read, read_text(paths));
                event.paths = Some(paths.clone());
                self.push(event);
            }
            Tool::Edit { edits } => {
                let changes = tool_changes(name, input);
                for (index, part) in edits.iter().enumerate() {
                    let mut event = TimelineEvent::new(at, TimelineKind::Edit, part.path.clone());
                    event.edit_status = Some(EditStatus::Pending);
                    event.path = Some(part.path.clone());
                    event.added = Some(part.added);
                    event.removed = Some(part.removed);
                    event.change = changes.get(index).cloned().flatten();
                    self.push(event);
                }
            }
            Tool::Command { command } => {
                let short = flat(command, COMMAND_MAX);
                let event = if is_test_command(command) {
                    TimelineEvent::new(at, TimelineKind::Test, "ran")
                } else {
                    TimelineEvent::new(at, TimelineKind::Command, short.clone())
                };
                self.push(TimelineEvent {
                    command: Some(short),
                    ..event
                });
            }
        }
        if !call_id.is_empty() {
            let is_edit = matches!(tool, Tool::Edit { .. });
            let count = self.drafts.len() - first;
            self.pending.insert(
                call_id.to_string(),
                Pending {
                    first,
                    count,
                    is_edit,
                },
            );
        }
    }

    fn result(&mut self, at: Option<i64>, call_id: &str, outcome: Outcome) {
        let Some(pending) = self.pending.remove(call_id) else {
            return;
        };
        let Some(draft) = self.drafts.get(pending.first).cloned() else {
            return;
        };
        if pending.is_edit {
            if let (Some(patch), 1) = (outcome.patch.as_deref(), pending.count) {
                let (added, removed) = patch_counts(patch);
                self.drafts[pending.first].added = Some(added);
                self.drafts[pending.first].removed = Some(removed);
            }
            let failed = outcome.failed || outcome.exit_code.is_some_and(|code| code != 0);
            let status = if failed {
                EditStatus::Failed
            } else {
                EditStatus::Succeeded
            };
            for part in self
                .drafts
                .get_mut(pending.first..pending.first + pending.count)
                .into_iter()
                .flatten()
            {
                part.edit_status = Some(status);
                part.edit_completed_at = at;
            }
        }
        if draft.is_kind(TimelineKind::Test) {
            self.finish_test(pending.first, &draft, &outcome);
        } else if draft.is_kind(TimelineKind::Command) && outcome.exit_code.is_some() {
            self.drafts[pending.first].ok = outcome.exit_code.map(|code| code == 0);
        } else if outcome.failed && !draft.is_kind(TimelineKind::Edit) {
            let text = match first_line(&outcome.output) {
                line if line.is_empty() => "The tool call failed".to_string(),
                line => line,
            };
            self.note(at, TimelineKind::Error, &text);
        } else if outcome.failed {
            let target = draft.path.as_deref().unwrap_or("a file");
            self.note(at, TimelineKind::Error, &format!("Could not edit {target}"));
        }
    }

    fn finish_test(&mut self, index: usize, draft: &TimelineEvent, outcome: &Outcome) {
        let counts = parse_test_counts(&outcome.output);
        let found = counts.clone().unwrap_or_default();
        let failures = found.failed.unwrap_or(0);
        let ok = match outcome.exit_code {
            Some(code) => code == 0 && failures == 0,
            None => !outcome.failed && failures == 0,
        };
        let mut updated = draft.clone();
        updated.passed = counts.as_ref().and_then(|c| c.passed);
        updated.failed = counts.as_ref().and_then(|c| c.failed);
        updated.ok = Some(ok);
        updated.text = test_summary(&found, Some(ok));
        self.drafts[index] = updated;
    }
}

fn finish(builder: &Builder) -> Vec<TimelineEvent> {
    let mut events: Vec<TimelineEvent> = builder
        .drafts
        .iter()
        .enumerate()
        .map(|(index, draft)| {
            let mut event = draft.clone();
            event.id = index.to_string();
            event
        })
        .collect();
    events.sort_by_key(|event| event.at);
    events
}

fn claude_record(builder: &mut Builder, record: &Value) {
    if record.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let at = record_time(record);
    let content = record
        .get("message")
        .and_then(|message| message.get("content"))
        .unwrap_or(&Value::Null);
    match record.get("type").and_then(Value::as_str) {
        Some("user") if record.get("isMeta").and_then(Value::as_bool) != Some(true) => {
            claude_user(builder, record, content, at)
        }
        Some("assistant") => claude_assistant(builder, content, at),
        _ => {}
    }
}

fn claude_user(builder: &mut Builder, record: &Value, content: &Value, at: Option<i64>) {
    let prompt = unpasted(&block_text(content, &["text"]));
    if is_prompt(&prompt) {
        let body = if prompt.chars().count() > PROMPT_MAX {
            flat(&prompt, PROMPT_MAX)
        } else {
            prompt
        };
        builder.note(at, TimelineKind::Prompt, &body);
    }
    let Some(parts) = content.as_array() else {
        return;
    };
    let patch: Option<Vec<Value>> = record
        .get("toolUseResult")
        .and_then(|result| result.get("structuredPatch"))
        .and_then(Value::as_array)
        .map(|hunks| {
            hunks
                .iter()
                .filter(|hunk| hunk.is_object())
                .cloned()
                .collect()
        });
    for part in parts
        .iter()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("tool_result"))
    {
        let outcome = Outcome {
            output: block_text(part.get("content").unwrap_or(&Value::Null), &["text"]),
            failed: part.get("is_error").and_then(Value::as_bool) == Some(true),
            exit_code: None,
            patch: patch.clone(),
        };
        builder.result(at, first_string(part, &["tool_use_id"]), outcome);
    }
}

fn claude_assistant(builder: &mut Builder, content: &Value, at: Option<i64>) {
    if let Some(text) = content.as_str() {
        builder.note(at, TimelineKind::Reply, &flat(text, REPLY_MAX));
        return;
    }
    let Some(parts) = content.as_array() else {
        return;
    };
    for part in parts {
        match part.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    builder.note(at, TimelineKind::Reply, &flat(text, REPLY_MAX));
                }
            }
            Some("tool_use") => {
                let input = part.get("input").cloned().unwrap_or(Value::Null);
                builder.call(
                    at,
                    first_string(part, &["id"]),
                    first_string(part, &["name"]),
                    &input,
                );
            }
            _ => {}
        }
    }
}

fn has_conversation_event(record: &Value) -> bool {
    record.get("type").and_then(Value::as_str) == Some("event_msg")
        && matches!(
            record
                .get("payload")
                .and_then(|payload| payload.get("type"))
                .and_then(Value::as_str),
            Some("user_message" | "agent_message")
        )
}

fn codex_record(builder: &mut Builder, record: &Value, has_events: bool) {
    let payload = record.get("payload").unwrap_or(&Value::Null);
    let at = record_time(record);
    match record.get("type").and_then(Value::as_str) {
        Some("event_msg") => codex_event(builder, payload, at, has_events),
        Some("response_item") => codex_item(builder, payload, at, has_events),
        _ => {}
    }
}

fn codex_event(builder: &mut Builder, payload: &Value, at: Option<i64>, has_events: bool) {
    let message = first_string(payload, &["message"]);
    match first_string(payload, &["type"]) {
        "user_message" if has_events && is_prompt(message) => {
            builder.note(at, TimelineKind::Prompt, &flat(message, PROMPT_MAX))
        }
        "agent_message" if has_events => {
            builder.note(at, TimelineKind::Reply, &flat(message, REPLY_MAX))
        }
        "error" => builder.note(at, TimelineKind::Error, &flat(message, ERROR_MAX)),
        _ => {}
    }
}

fn codex_item(builder: &mut Builder, payload: &Value, at: Option<i64>, has_events: bool) {
    let kind = first_string(payload, &["type"]);
    if kind == "message" && !has_events {
        let body = block_text(
            payload.get("content").unwrap_or(&Value::Null),
            &["input_text", "output_text"],
        );
        match first_string(payload, &["role"]) {
            "assistant" => builder.note(at, TimelineKind::Reply, &flat(&body, REPLY_MAX)),
            "user" if is_prompt(&body) => {
                builder.note(at, TimelineKind::Prompt, &flat(&body, PROMPT_MAX))
            }
            _ => {}
        }
        return;
    }
    if let Some(tool) = codex_tool(payload) {
        builder.call(
            at,
            first_string(payload, &["call_id", "id"]),
            &tool.name,
            &tool.input,
        );
        return;
    }
    if kind.ends_with("_output") {
        let output = codex_output(payload.get("output").unwrap_or(&Value::Null));
        builder.result(at, first_string(payload, &["call_id"]), output);
    }
}

/// Reads an append-only log in pieces and keeps the events it has seen so far.
pub struct LineParser {
    agent: LineAgent,
    builder: Builder,
    has_events: bool,
}

impl LineParser {
    /// Adds whole lines of log text.
    pub fn feed(&mut self, text: &str) {
        let all = records(text);
        match self.agent {
            LineAgent::Claude => {
                for record in &all {
                    claude_record(&mut self.builder, record);
                }
            }
            LineAgent::Codex => {
                self.has_events = self.has_events || all.iter().any(has_conversation_event);
                for record in &all {
                    codex_record(&mut self.builder, record, self.has_events);
                }
            }
        }
    }

    /// Every event so far, oldest first.
    pub fn events(&self) -> Vec<TimelineEvent> {
        finish(&self.builder)
    }
}

/// A parser for one log of the given agent format.
pub fn create_line_parser(agent: LineAgent) -> LineParser {
    LineParser {
        agent,
        builder: Builder::default(),
        has_events: false,
    }
}

/// The events of a whole log text.
pub fn parse_timeline(agent: LineAgent, text: &str) -> Vec<TimelineEvent> {
    let mut parser = create_line_parser(agent);
    parser.feed(text);
    parser.events()
}
