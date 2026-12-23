//! Rows that are not one Claude tool call: reasoning, slash commands, pictures, connector calls and Antigravity's calls.

use crate::diff::{self, LineKind};
use crate::tools::{bounded, card, flat, row, shape};
use crate::{Change, ToolCall, Turn};
use dawsha_timeline::agy::AgyCall;
use serde_json::Value;

/// A row for the agent's reasoning, closed until opened. Nothing is added for empty reasoning.
pub(crate) fn thought(out: &mut Vec<Turn>, id: String, text: &str) {
    let output = bounded(text);
    if output.is_empty() {
        return;
    }
    row(
        out,
        ToolCall {
            id,
            verb: "Thought".into(),
            output,
            done: true,
            ..ToolCall::default()
        },
    );
}

/// The quiet row of a slash command the person ran.
pub(crate) fn slash(out: &mut Vec<Turn>, id: String, command: &str) {
    row(
        out,
        ToolCall {
            id: format!("cmd:{id}"),
            verb: "Ran".into(),
            target: flat(command),
            done: true,
            ..ToolCall::default()
        },
    );
}

/// What the last slash command printed; ignored when the last row is not one.
pub(crate) fn slash_output(out: &mut [Turn], printed: &str) {
    let call = out.last_mut().and_then(|turn| turn.tool.as_mut());
    if let Some(call) = call.filter(|call| call.id.starts_with("cmd:")) {
        call.output = bounded(printed);
    }
}

/// Puts the pictures a call returned on its row.
pub(crate) fn pictured(out: &mut [Turn], id: Option<&str>, images: Vec<Vec<u8>>) {
    if images.is_empty() {
        return;
    }
    let waiting = out.iter_mut().rev().find(|turn| {
        turn.tool
            .as_ref()
            .is_some_and(|call| id.is_some_and(|id| call.id == id))
    });
    if let Some(turn) = waiting {
        turn.image_data
            .extend(images.into_iter().map(std::sync::Arc::from));
    }
}

/// Adds the row of one Antigravity tool call, in the words the other agents' rows use.
pub(crate) fn agy_call(out: &mut Vec<Turn>, id: String, call: &AgyCall, folder: &str) {
    let mut shaped = match call.name.as_str() {
        "run_command" => {
            let input = serde_json::json!({
                "command": call.text("CommandLine"),
                "description": call.text("toolSummary"),
            });
            shape("Bash", &input, folder)
        }
        "update_steps" => todos_call(call),
        "invoke_subagent" => ToolCall {
            verb: "Agent".into(),
            target: flat(call.first(&["Role", "TypeName", "Prompt"])),
            ..ToolCall::default()
        },
        "read_file" if !call.path().is_empty() => shape(
            "Read",
            &serde_json::json!({ "file_path": call.path() }),
            folder,
        ),
        name => agy_other(name, call),
    };
    shaped.id = id;
    row(out, shaped);
}

fn todos_call(call: &AgyCall) -> ToolCall {
    let input = serde_json::json!({ "todos": call.todos() });
    ToolCall {
        verb: "TodoWrite".into(),
        card: card("TodoWrite", &input),
        ..ToolCall::default()
    }
}

/// A call that writes a file, or any other tool under its own name.
fn agy_other(name: &str, call: &AgyCall) -> ToolCall {
    let lower = name.to_ascii_lowercase();
    let writes = ["edit", "replace", "patch", "write", "create"]
        .iter()
        .any(|word| lower.contains(word));
    let path = call.path();
    if !writes || path.is_empty() {
        return ToolCall {
            verb: flat(&name.replace('_', " ")),
            target: flat(call.summary()),
            ..ToolCall::default()
        };
    }
    let content = call.first(&["Content", "ReplacementContent", "CodeContent"]);
    let created = lower.contains("write") || lower.contains("create");
    ToolCall {
        verb: if created { "Created" } else { "Edited" }.into(),
        target: path.to_string(),
        path: Some(path.to_string()),
        added: dawsha_timeline::tool::line_count(content),
        change: Some(if created {
            Change::Create
        } else {
            Change::Edit
        }),
        diff: diff::from_whole(LineKind::Add, content),
        ..ToolCall::default()
    }
}

/// Adds the row of a Codex connector call, with what it returned.
pub(crate) fn codex_mcp(out: &mut Vec<Turn>, item: &Value, id: String) {
    let title = item["arguments"]["title"]
        .as_str()
        .filter(|title| !title.is_empty())
        .map_or_else(
            || {
                let part = |key: &str| item[key].as_str().unwrap_or("").to_string();
                format!("{}.{}", part("server"), part("tool"))
            },
            str::to_string,
        );
    let output = crate::transcript::content_text(&item["result"]["content"]);
    let failed = item["result"]["isError"] == true || item["status"] == "failed";
    row(
        out,
        ToolCall {
            id: item["id"].as_str().map_or(id, str::to_string),
            verb: "Used".into(),
            target: flat(&title),
            output: bounded(&output),
            note: failed.then(|| "failed".to_string()),
            failed,
            done: true,
            ..ToolCall::default()
        },
    );
}
