//! One record of a Claude Code session log.

use crate::reader::LogReader;
use crate::transcript::{
    alert, compacted, content_text, inline_images, notice, push, push_with_images, stamp,
    COMPACTED, INTERRUPTED,
};
use crate::{rows, tools, NoticeKind, Turn};
use dawsha_timeline::transcript::unpasted;
use serde_json::Value;

/// Tags the harness writes into user records; such text is not the person's.
const SYSTEM_TAGS: [&str; 7] = [
    "<command-",
    "<local-command-",
    "<system-reminder",
    "<ide_",
    "<bash-",
    "<task-notification",
    "<persisted-output",
];

pub(crate) fn record(state: &mut LogReader, record: &Value, out: &mut Vec<Turn>) {
    if !state.helper && record.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let kind = record.get("type").and_then(Value::as_str).unwrap_or("");
    let at = dawsha_timeline::transcript::record_time(record);
    let before = out.len();
    let meta = record.get("isMeta").and_then(Value::as_bool) == Some(true);
    match kind {
        "user" if !meta => user(state, record, out),
        "system" if record["subtype"] == "compact_boundary" => {
            notice(out, COMPACTED, String::new());
            stamp(out, before, at);
        }
        "assistant" => {
            assistant(state, record, out);
            stamp(out, before, at);
        }
        "queue-operation" => absorbed(record, out),
        _ => {}
    }
}

/// A message typed while the agent was busy is logged only as a queue operation when the agent takes it in mid-turn.
fn absorbed(record: &Value, out: &mut Vec<Turn>) {
    if record["operation"] != "remove" || record["reason"] != "absorbed_mid_turn" {
        return;
    }
    let text = unpasted(record["content"].as_str().unwrap_or(""));
    let text = text.trim();
    if text.is_empty() || SYSTEM_TAGS.iter().any(|tag| text.starts_with(tag)) {
        return;
    }
    let before = out.len();
    push(out, "user", text.into());
    stamp(
        out,
        before,
        dawsha_timeline::transcript::record_time(record),
    );
}

fn user(state: &mut LogReader, record: &Value, out: &mut Vec<Turn>) {
    let content = record.pointer("/message/content").unwrap_or(&Value::Null);
    let text = unpasted(&content_text(content));
    let images = inline_images(content);
    let before = out.len();
    if record["isCompactSummary"] == true {
        compacted(out, &text);
    } else if text.trim().starts_with("[Request interrupted") {
        notice(out, INTERRUPTED, String::new());
    } else if slash_command(state, record, text.trim(), out) {
    } else if !text.trim().starts_with('<') {
        push_with_images(out, "user", text.trim().into(), images);
    } else if !images.is_empty() {
        push_with_images(out, "user", String::new(), images);
    }
    if let (Some(id), Some(turn)) = (
        record["uuid"].as_str(),
        out.get_mut(before).filter(|turn| turn.role == "user"),
    ) {
        turn.id = id.into();
    }
    stamp(
        out,
        before,
        dawsha_timeline::transcript::record_time(record),
    );
    for part in content.as_array().into_iter().flatten() {
        if part["type"] == "tool_result" {
            tool_result(record, part, out);
        }
    }
}

fn tool_result(record: &Value, part: &Value, out: &mut Vec<Turn>) {
    let content = part.get("content").unwrap_or(&Value::Null);
    let output = content_text(content);
    let id = part["tool_use_id"].as_str();
    let failed = part["is_error"] == true;
    tools::answered(out, id, record.get("toolUseResult"));
    tools::patched(out, id, record.get("toolUseResult"));
    rows::pictured(out, id, inline_images(content));
    if !tools::result(out, id, &output, failed) {
        push(out, "tool", output);
    }
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}>"))?;
    let (inside, _) = rest.split_once(&format!("</{tag}>"))?;
    Some(inside.trim())
}

/// A slash command and what it printed arrive as tagged text; both become one quiet row.
fn slash_command(state: &mut LogReader, record: &Value, text: &str, out: &mut Vec<Turn>) -> bool {
    if !text.starts_with("<command-") && !text.starts_with("<local-command-stdout>") {
        return false;
    }
    if let Some(name) = between(text, "command-name") {
        let args = between(text, "command-args").unwrap_or("");
        state.rows += 1;
        let id = record["uuid"]
            .as_str()
            .map_or_else(|| state.rows.to_string(), str::to_string);
        rows::slash(out, id, format!("{name} {args}").trim());
        return true;
    }
    let Some(printed) = between(text, "local-command-stdout") else {
        return false;
    };
    rows::slash_output(out, printed);
    true
}

fn assistant(state: &mut LogReader, record: &Value, out: &mut Vec<Turn>) {
    let api_error = record["apiError"].as_str().unwrap_or("");
    let limit = api_error == "usage_limit_reached" || record["error"] == "rate_limit";
    let error = !api_error.is_empty() || record["isApiErrorMessage"] == true;
    let content = record.pointer("/message/content").and_then(Value::as_array);
    for part in content.into_iter().flatten() {
        match part["type"].as_str() {
            Some("text") => {
                let text = part["text"].as_str().unwrap_or("");
                if limit {
                    let resets_at = record
                        .pointer("/apiErrorParams/rate_limit_info/resetsAt")
                        .and_then(Value::as_i64)
                        .map(|seconds| seconds.saturating_mul(1000));
                    alert(out, NoticeKind::Limit { resets_at }, text, None);
                } else if error {
                    alert(out, NoticeKind::Error, text, None);
                } else {
                    push(out, "assistant", text.to_string());
                }
            }
            Some("thinking") => {
                state.rows += 1;
                let text = part["thinking"].as_str().unwrap_or("");
                rows::thought(out, format!("th:{}", state.rows), text);
            }
            Some("tool_use") => {
                tools::claude_call(out, part, &state.folder);
                if state.helper {
                    named(out, part);
                }
            }
            _ => {}
        }
    }
}

/// Says the row just added with the tool's own name.
fn named(out: &mut [Turn], part: &Value) {
    let Some(call) = out.last_mut().and_then(|turn| turn.tool.as_mut()) else {
        return;
    };
    call.verb = part["name"].as_str().unwrap_or("tool").to_string();
    if let Some(pattern) = part["input"]["pattern"].as_str() {
        call.target = tools::flat(pattern);
    }
}
