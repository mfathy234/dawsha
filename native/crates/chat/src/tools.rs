//! Turns the tool calls of an agent's log into the chat's tool rows: what each call did and what it printed.

use crate::diff::{self, LineKind, ToolDiff};
use crate::shell::{note_of, shell_label};
use crate::{Change, TodoState, ToolCall, ToolCard, Turn};
use dawsha_timeline::tool::{classify_tool, command_text, tool_changes, Tool};
use serde_json::Value;

const TARGET_MAX: usize = 200;
const OUTPUT_MAX: usize = 4_000;
const TODOS_MAX: usize = 60;
const CARD_TEXT_MAX: usize = 240;
const PLAN_MAX: usize = 24_000;

pub(crate) fn flat(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= TARGET_MAX {
        return line;
    }
    let head: String = line.chars().take(TARGET_MAX).collect();
    format!("{head}…")
}

pub(crate) fn bounded(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= OUTPUT_MAX {
        return text.to_string();
    }
    let head: String = text.chars().take(OUTPUT_MAX).collect();
    format!("{head}\n…")
}

pub(crate) fn row(out: &mut Vec<Turn>, call: ToolCall) {
    let text = if call.verb == "Ran" {
        call.target.clone()
    } else {
        format!("{} {}", call.verb, call.target).trim().to_string()
    };
    out.push(Turn {
        role: "tool".into(),
        text,
        tool: Some(Box::new(call)),
        ..Turn::default()
    });
}

pub(crate) fn shape(name: &str, input: &Value, folder: &str) -> ToolCall {
    let mut call = ToolCall {
        verb: name.to_string(),
        ..ToolCall::default()
    };
    match classify_tool(name, input) {
        Some(Tool::Edit { edits }) => {
            let lower = name.to_ascii_lowercase();
            let create = matches!(lower.as_str(), "write" | "create_file" | "write_file");
            let deleted = tool_changes(name, input)
                .iter()
                .flatten()
                .any(|change| change.deleted);
            call.change = Some(match (deleted, create) {
                (true, _) => Change::Delete,
                (false, true) => Change::Create,
                (false, false) => Change::Edit,
            });
            call.verb = if create { "Created" } else { "Edited" }.into();
            call.added = edits.iter().map(|edit| edit.added).sum();
            call.removed = edits.iter().map(|edit| edit.removed).sum();
            call.target = edits
                .first()
                .map(|edit| edit.path.clone())
                .unwrap_or_default();
            call.path = Some(call.target.clone());
            call.diff = diff::from_input(input);
            if edits.len() > 1 {
                call.target = format!("{} and {} more", call.target, edits.len() - 1);
            }
        }
        Some(Tool::Read { paths }) => {
            let search = matches!(
                name.to_ascii_lowercase().as_str(),
                "glob" | "grep" | "ls" | "list_directory" | "search_file_content" | "grep_search"
            );
            call.verb = if search { "Searched" } else { "Read" }.into();
            call.target = flat(&paths.join(", "));
            if !search && paths.len() == 1 {
                call.path = paths.first().cloned();
            }
        }
        Some(Tool::Command { command }) => {
            call.verb = "Ran".into();
            call.target = flat(&command);
            let description = input.get("description").and_then(Value::as_str);
            shell_label(&mut call, &command, description.unwrap_or(""), folder);
        }
        None => {
            let argument = ["description", "query", "url", "prompt", "skill"]
                .iter()
                .find_map(|key| input.get(key).and_then(Value::as_str));
            call.target = flat(argument.unwrap_or_default());
        }
    }
    call
}

/// Adds the row of one Claude `tool_use` part.
pub(crate) fn claude_call(out: &mut Vec<Turn>, part: &Value, folder: &str) {
    let name = part.get("name").and_then(Value::as_str).unwrap_or("tool");
    let mut call = shape(name, part.get("input").unwrap_or(&Value::Null), folder);
    call.id = part.get("id").and_then(Value::as_str).unwrap_or("").into();
    call.card = card(name, part.get("input").unwrap_or(&Value::Null));
    row(out, call);
}

fn clip(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

pub(crate) fn card(name: &str, input: &Value) -> Option<ToolCard> {
    match name {
        "TodoWrite" => {
            let todos: Vec<_> = input
                .get("todos")?
                .as_array()?
                .iter()
                .take(TODOS_MAX)
                .filter_map(todo)
                .collect();
            (!todos.is_empty()).then_some(ToolCard::Todos(todos))
        }
        "ExitPlanMode" => {
            let plan = clip(input.get("plan")?.as_str()?, PLAN_MAX);
            (!plan.is_empty()).then_some(ToolCard::Plan(plan))
        }
        _ => None,
    }
}

fn todo(raw: &Value) -> Option<(String, TodoState)> {
    let text = ["content", "activeForm", "text"]
        .iter()
        .filter_map(|key| raw.get(key).and_then(Value::as_str))
        .map(|text| clip(text, CARD_TEXT_MAX))
        .find(|text| !text.is_empty())?;
    let state = match raw.get("status").and_then(Value::as_str) {
        Some("completed") => TodoState::Done,
        Some("in_progress") => TodoState::Active,
        _ => TodoState::Pending,
    };
    Some((text, state))
}

/// Keeps what the person chose for an AskUserQuestion, once the log records it.
pub(crate) fn answered(out: &mut [Turn], id: Option<&str>, result: Option<&Value>) {
    let Some(answers) = result.and_then(|result| result.get("answers")?.as_object()) else {
        return;
    };
    let entries: Vec<(String, String)> = answers
        .iter()
        .filter_map(|(question, answer)| {
            let answer = match answer.as_array() {
                Some(parts) => parts
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                None => answer.as_str()?.to_string(),
            };
            let question = clip(question, CARD_TEXT_MAX);
            let answer = clip(&answer, CARD_TEXT_MAX);
            (!question.is_empty() && !answer.is_empty()).then_some((question, answer))
        })
        .collect();
    let waiting = out
        .iter_mut()
        .rev()
        .filter_map(|turn| turn.tool.as_mut())
        .find(|call| id.is_some_and(|id| call.id == id));
    if let Some(call) = waiting.filter(|_| !entries.is_empty()) {
        call.card = Some(ToolCard::Answers(entries));
    }
}

/// Replaces what an edit asked for with the numbered hunks its result records.
pub(crate) fn patched(out: &mut [Turn], id: Option<&str>, result: Option<&Value>) {
    let Some(found) = result
        .and_then(|result| result.get("structuredPatch"))
        .and_then(diff::from_patch)
    else {
        return;
    };
    let waiting = out
        .iter_mut()
        .rev()
        .filter_map(|turn| turn.tool.as_mut())
        .find(|call| id.is_some_and(|id| call.id == id));
    if let Some(call) = waiting.filter(|call| call.change.is_some()) {
        call.diff = Some(found);
    }
}

/// Gives a call its result. False when no row waits for it.
pub(crate) fn result(out: &mut [Turn], id: Option<&str>, output: &str, failed: bool) -> bool {
    let Some(id) = id.filter(|id| !id.is_empty()) else {
        return false;
    };
    let waiting = out
        .iter_mut()
        .rev()
        .filter_map(|turn| turn.tool.as_mut())
        .find(|call| call.id == id);
    let Some(call) = waiting else {
        return false;
    };
    call.output = bounded(output);
    call.note = note_of(call, output, failed);
    call.failed = failed;
    call.done = true;
    true
}

/// Adds the row of a Codex command, with its output.
pub(crate) fn codex_command(out: &mut Vec<Turn>, item: &Value, folder: &str) {
    let command = command_text(item);
    let code = item.get("exit_code").and_then(Value::as_i64).unwrap_or(0);
    let output = item["aggregated_output"].as_str().unwrap_or("");
    let mut call = ToolCall {
        verb: "Ran".into(),
        target: flat(&command),
        output: bounded(output),
        failed: code != 0 || item["status"] == "failed",
        done: true,
        ..ToolCall::default()
    };
    shell_label(&mut call, &command, "", folder);
    call.note = note_of(&call, output, call.failed);
    row(out, call);
}

/// Adds one row per file of a Codex file change.
pub(crate) fn codex_change(out: &mut Vec<Turn>, item: &Value) {
    let Some(changes) = item.get("changes").and_then(Value::as_object) else {
        return;
    };
    let failed = item.get("status").and_then(Value::as_str) == Some("failed");
    for (path, change) in changes {
        row(out, changed_file(path, change, failed));
    }
}

fn changed_file(path: &str, change: &Value, failed: bool) -> ToolCall {
    let kind = match change.get("type").and_then(Value::as_str) {
        Some("add") => Change::Create,
        Some("delete") => Change::Delete,
        _ => Change::Edit,
    };
    let (added, removed) = changed_lines(kind, change);
    ToolCall {
        verb: match kind {
            Change::Create => "Created",
            Change::Delete => "Deleted",
            Change::Edit => "Edited",
        }
        .into(),
        target: path.to_string(),
        path: Some(path.to_string()),
        added,
        removed,
        change: Some(kind),
        diff: change_diff(kind, change),
        failed,
        done: true,
        ..ToolCall::default()
    }
}

fn field<'a>(change: &'a Value, key: &str) -> &'a str {
    change.get(key).and_then(Value::as_str).unwrap_or("")
}

fn changed_lines(kind: Change, change: &Value) -> (u64, u64) {
    let lines = |mark: char| {
        let found = field(change, "unified_diff")
            .lines()
            .filter(|line| line.starts_with(mark))
            .filter(|line| !line.starts_with("+++") && !line.starts_with("---"))
            .count();
        u64::try_from(found).unwrap_or(u64::MAX)
    };
    let whole = dawsha_timeline::tool::line_count(field(change, "content"));
    match kind {
        Change::Create => (whole.max(lines('+')), 0),
        Change::Delete => (0, whole.max(lines('-'))),
        Change::Edit => (lines('+'), lines('-')),
    }
}

fn change_diff(kind: Change, change: &Value) -> Option<ToolDiff> {
    let content = field(change, "content");
    match kind {
        Change::Create if !content.is_empty() => diff::from_whole(LineKind::Add, content),
        Change::Delete if !content.is_empty() => diff::from_whole(LineKind::Del, content),
        _ => diff::from_unified(field(change, "unified_diff")),
    }
}
