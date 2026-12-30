//! Reads Claude, Codex and Antigravity session logs into plain chat turns, and the text rules the readers share.

use crate::follow::Follower;
pub(crate) use crate::reader::LogReader;
use crate::{NoticeKind, Turn};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use std::io;
use std::path::Path;

/// The words of the quiet row where part of a long log is not shown.
pub const SHORTENED: &str = "Shortened: part of this long log is not shown here.";
/// The words of the quiet row where the person stopped the agent.
pub const INTERRUPTED: &str = "Stopped";
/// The words of the quiet row where the agent summed up the conversation so far.
pub const COMPACTED: &str = "Conversation compacted";

/// Reads the first and last portions of a large transcript using the Dawsha 1 8 MiB window.
pub fn read_file(agent: &str, path: &Path, max_bytes: usize) -> io::Result<Vec<Turn>> {
    let mut follower = Follower::new(agent, "", path, max_bytes);
    follower.refresh()?;
    Ok(follower.turns().to_vec())
}

/// Parses supported agent records into user, assistant, and tool turns.
pub fn parse(agent: &str, text: &str) -> Vec<Turn> {
    let mut reader = LogReader::new(agent, "");
    reader.feed(text);
    reader.turns().to_vec()
}

/// The same for the log of one helper. Each call is named by its tool, and a search by what it looks for.
pub fn parse_helper(agent: &str, text: &str) -> Vec<Turn> {
    let mut reader = LogReader::new(agent, "");
    reader.helper = true;
    reader.feed(text);
    reader.turns().to_vec()
}

pub(crate) fn clean(text: String) -> String {
    let mut value = text;
    for tag in [
        "system-reminder",
        "local-command-caveat",
        "local-command-stdout",
        "local-command-stderr",
        "bash-input",
        "bash-stdout",
        "bash-stderr",
        "task-notification",
        "user-prompt-submit-hook",
        "environment_context",
        "ide_opened_file",
        "ide_selection",
        "ide_diagnostics",
        "command-message",
        "user_instructions",
        "INSTRUCTIONS",
    ] {
        let open = format!("<{tag}");
        while let Some(start) = value.find(&open) {
            let end = value[start..]
                .find(&format!("</{tag}>"))
                .map(|offset| start + offset + tag.len() + 3)
                .unwrap_or(value.len());
            cut(&mut value, start, end);
        }
    }
    // The heading Codex puts over the instruction files, once the block under it is gone.
    let left = value.trim();
    if left.starts_with("# AGENTS.md instructions") && !left.contains('\n') {
        return String::new();
    }
    // Line breaks stay: paragraphs, lists, tables and fences are read from them.
    value
        .replace("\r\n", "\n")
        .trim_matches(['\n', '\r'])
        .trim_end()
        .to_string()
}

/// Takes a tagged block out, leaving one space where it stood inside a line.
fn cut(value: &mut String, start: usize, end: usize) {
    let head = value[..start].trim_end_matches([' ', '\t']).len();
    let tail = value.len() - value[end..].trim_start_matches([' ', '\t']).len();
    let inside = head > 0
        && tail < value.len()
        && !value[..head].ends_with('\n')
        && !value[tail..].starts_with(['\n', '\r']);
    value.replace_range(head..tail, if inside { " " } else { "" });
}

pub(crate) fn notice(out: &mut Vec<Turn>, text: &str, detail: String) {
    out.push(Turn {
        role: "notice".into(),
        text: text.into(),
        detail,
        ..Turn::default()
    });
}

/// A notice for an error or a usage limit, worded by the log.
pub(crate) fn alert(out: &mut Vec<Turn>, kind: NoticeKind, text: &str, at: Option<i64>) {
    let text: String = text.trim().chars().take(600).collect();
    if text.is_empty() {
        return;
    }
    out.push(Turn {
        role: "notice".into(),
        text,
        at,
        notice: Some(kind),
        ..Turn::default()
    });
}

/// The summary a compaction left belongs to its row, which the boundary record may have written already.
pub(crate) fn compacted(out: &mut Vec<Turn>, summary: &str) {
    match out.last_mut().filter(|turn| turn.text == COMPACTED) {
        Some(row) => row.detail = summary.trim().to_string(),
        None => notice(out, COMPACTED, summary.trim().to_string()),
    }
}

pub(crate) fn push(out: &mut Vec<Turn>, role: &str, text: String) {
    push_with_images(out, role, text, Vec::new());
}

pub(crate) fn push_with_images(
    out: &mut Vec<Turn>,
    role: &str,
    text: String,
    image_data: Vec<Vec<u8>>,
) {
    let text = clean(text);
    if !text.trim().is_empty() || !image_data.is_empty() {
        out.push(Turn {
            role: role.into(),
            text,
            image_data: image_data.into_iter().map(std::sync::Arc::from).collect(),
            ..Turn::default()
        });
    }
}

pub(crate) fn inline_images(content: &Value) -> Vec<Vec<u8>> {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| {
            let source = part.get("source")?;
            if part.get("type")?.as_str()? != "image" || source.get("type")?.as_str()? != "base64" {
                return None;
            }
            decode_image(source.get("data")?.as_str()?)
        })
        .collect()
}

pub(crate) fn decode_image(encoded: &str) -> Option<Vec<u8>> {
    let longest = crate::images::MAX_IMAGE_BYTES.saturating_mul(2);
    if u64::try_from(encoded.len()).is_ok_and(|length| length > longest) {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    (u64::try_from(bytes.len()).is_ok_and(|length| length <= crate::images::MAX_IMAGE_BYTES)
        && crate::images::image_type(&bytes).is_some())
    .then_some(bytes)
}

pub(crate) fn content_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn stamp(out: &mut [Turn], from: usize, at: Option<i64>) {
    for turn in out.iter_mut().skip(from) {
        turn.at = at;
    }
}
