//! Review comments on lines of a diff, as Dawsha 1 keeps them under `reviewDrafts`.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Component, Path};

/// How many comments are kept.
pub const MAX_DRAFTS: usize = 300;
const MAX_TEXT: usize = 4000;
const SNIPPET_LINES: usize = 3;
const SNIPPET_CHARS: usize = 160;
const SEARCH_LIMIT: usize = 8000;

/// Whether a comment still waits to be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftStatus {
    Open,
    Sent,
    Dismissed,
}

/// One comment on a line of a checkout's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDraft {
    pub id: String,
    /// The checkout the diff is from.
    pub folder: String,
    /// The session the comment is for, as Dawsha 1 wrote it.
    pub pane_id: Option<String>,
    /// Path relative to the checkout.
    pub path: String,
    pub line: usize,
    pub end_line: Option<usize>,
    /// A short hash of the line's text, to find the line again after it moves.
    pub hash: String,
    pub snippet: Vec<String>,
    pub text: String,
    /// Words still in the box when the window closed. Never sent; the box opens with them again.
    pub typed: Option<String>,
    pub status: DraftStatus,
    pub created_at: u64,
    pub sent_at: Option<u64>,
}

impl ReviewDraft {
    /// The file's name and line, as a comment is named.
    pub fn place(&self) -> String {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        match self.end_line {
            Some(end) => format!("{name}:{}-{end}", self.line),
            None => format!("{name}:{}", self.line),
        }
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn base36(mut value: u32) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit(value % 36, 36).unwrap_or('0'));
        value /= 36;
        if value == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

/// A stable hash of a line's text, ignoring spacing at the ends and runs of blanks. Dawsha 1's value.
pub fn line_hash(text: &str) -> String {
    let mut hash = 0x811c_9dc5_u32;
    for unit in one_line(text).encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let padded = format!("{:0>6}", base36(hash));
    padded[padded.len() - 6..].to_string()
}

/// The line a comment belongs to now: its own if it still matches, else the nearest with the same content.
/// None means the commented line is gone.
pub fn anchor(draft: &ReviewDraft, lines: &[&str]) -> Option<usize> {
    let at = draft.line;
    let inside = at >= 1 && at <= lines.len();
    if draft.hash.is_empty() {
        return inside.then_some(at);
    }
    if inside && line_hash(lines[at - 1]) == draft.hash {
        return Some(at);
    }
    lines
        .iter()
        .take(SEARCH_LIMIT)
        .enumerate()
        .filter(|(_, line)| line_hash(line) == draft.hash)
        .map(|(index, _)| index + 1)
        .min_by_key(|number| number.abs_diff(at))
}

fn clip(text: &str) -> String {
    match text.char_indices().nth(SNIPPET_CHARS) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]),
        None => text.to_string(),
    }
}

/// The commented line with its neighbours, `+` before the lines the change added.
pub fn snippet_at(lines: &[&str], line: usize, added: &BTreeSet<usize>) -> Vec<String> {
    if line < 1 || line > lines.len() {
        return Vec::new();
    }
    (line.saturating_sub(1).max(1)..=(line + 1).min(lines.len()))
        .map(|number| {
            let mark = if added.contains(&number) { '+' } else { ' ' };
            format!("{mark} {}", clip(lines[number - 1].trim_end()))
        })
        .collect()
}

/// The open comments of a checkout that have words, in file and line order.
pub fn sendable<'a>(drafts: &'a [ReviewDraft], folder: &str) -> Vec<&'a ReviewDraft> {
    let mut ready: Vec<&ReviewDraft> = drafts
        .iter()
        .filter(|draft| {
            draft.status == DraftStatus::Open
                && !one_line(&draft.text).is_empty()
                && crate::files_ui::same_folder(Some(&draft.folder), Some(folder))
        })
        .collect();
    ready.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    ready
}

/// One message for the session: each comment with its place, a few rows of the diff and the words.
/// `prefix` is the checkout's place inside its repository. Empty when there is nothing to say.
pub fn message(ready: &[&ReviewDraft], prefix: &str, note: &str) -> String {
    let note = one_line(note);
    if ready.is_empty() {
        return if note.is_empty() {
            String::new()
        } else {
            format!("Review note: {note}")
        };
    }
    let count = ready.len();
    let plural = if count == 1 { "" } else { "s" };
    let mut lines = vec![format!("Review of your changes: {count} comment{plural}.")];
    for (index, draft) in ready.iter().enumerate() {
        let path = draft
            .path
            .strip_prefix(prefix)
            .filter(|_| !prefix.is_empty())
            .and_then(|rest| rest.strip_prefix('/'))
            .unwrap_or(draft.path.as_str());
        let place = match draft.end_line {
            Some(end) => format!("{}-{end}", draft.line),
            None => draft.line.to_string(),
        };
        lines.push(String::new());
        lines.push(format!("{}. {path}:{place}", index + 1));
        lines.extend(draft.snippet.iter().map(|row| format!("   {row}")));
        lines.push(format!("   {}", one_line(&draft.text)));
    }
    if !note.is_empty() {
        lines.push(String::new());
        lines.push(format!("Overall: {note}"));
    }
    lines.join("\n")
}

/// Drops the oldest finished comments first when there are too many.
pub fn keep(drafts: &mut Vec<ReviewDraft>) {
    while drafts.len() > MAX_DRAFTS {
        let oldest = drafts
            .iter()
            .enumerate()
            .filter(|(_, draft)| draft.status != DraftStatus::Open)
            .min_by_key(|(_, draft)| draft.created_at)
            .map_or(0, |(index, _)| index);
        drafts.remove(oldest);
    }
}

/// Whether a path stays inside its checkout, read as Windows does on every system: the drafts may come from there.
fn relative(path: &str) -> bool {
    let slashed = path.replace('\\', "/");
    !path.is_empty()
        && !dawsha_git::is_absolute_path(path)
        && Path::new(&slashed)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn one(value: &Value) -> Option<ReviewDraft> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let number = |key: &str| value.get(key).and_then(Value::as_u64);
    let id = text("id").filter(|id| !id.is_empty())?;
    let path = text("path").filter(|path| relative(path))?;
    let line = usize::try_from(number("line")?).ok()?;
    let body: String = text("text")?.chars().take(MAX_TEXT).collect();
    let typed: Option<String> = text("typed")
        .map(|typed| typed.chars().take(MAX_TEXT).collect::<String>())
        .filter(|typed| !one_line(typed).is_empty());
    if one_line(&body).is_empty() && typed.is_none() {
        return None;
    }
    Some(ReviewDraft {
        id: id.chars().take(80).collect(),
        folder: text("folder")?.to_string(),
        pane_id: text("paneId")
            .filter(|id| !id.is_empty())
            .map(str::to_string),
        path: path.to_string(),
        line,
        end_line: number("endLine")
            .and_then(|end| usize::try_from(end).ok())
            .filter(|end| *end > line),
        hash: text("hash").unwrap_or_default().chars().take(12).collect(),
        snippet: value
            .get("snippet")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter_map(Value::as_str)
                    .take(SNIPPET_LINES)
                    .map(clip)
                    .collect()
            })
            .unwrap_or_default(),
        text: body,
        typed,
        status: match text("status") {
            Some("sent") => DraftStatus::Sent,
            Some("dismissed") => DraftStatus::Dismissed,
            _ => DraftStatus::Open,
        },
        created_at: number("createdAt").unwrap_or(0),
        sent_at: number("sentAt"),
    })
}

/// Reads saved comments, leaving out the ones that are not usable.
pub fn parse(value: Option<&Value>) -> Vec<ReviewDraft> {
    let mut seen = BTreeSet::new();
    let mut drafts: Vec<ReviewDraft> = value
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(one)
                .filter(|draft| seen.insert(draft.id.clone()))
                .collect()
        })
        .unwrap_or_default();
    keep(&mut drafts);
    drafts
}

/// The comments as the settings file holds them. A comment still without words is not saved.
pub fn to_json(drafts: &[ReviewDraft]) -> Vec<Value> {
    drafts
        .iter()
        .filter(|draft| {
            !one_line(&draft.text).is_empty()
                || draft
                    .typed
                    .as_deref()
                    .is_some_and(|t| !one_line(t).is_empty())
        })
        .map(|draft| {
            let mut row = json!({
                "id": draft.id,
                "folder": draft.folder,
                "path": draft.path,
                "line": draft.line,
                "hash": draft.hash,
                "snippet": draft.snippet,
                "text": draft.text,
                "status": match draft.status {
                    DraftStatus::Open => "open",
                    DraftStatus::Sent => "sent",
                    DraftStatus::Dismissed => "dismissed",
                },
                "createdAt": draft.created_at,
            });
            if let Some(pane) = &draft.pane_id {
                row["paneId"] = json!(pane);
            }
            if let Some(typed) = &draft.typed {
                row["typed"] = json!(typed);
            }
            if let Some(end) = draft.end_line {
                row["endLine"] = json!(end);
            }
            if let Some(sent) = draft.sent_at {
                row["sentAt"] = json!(sent);
            }
            row
        })
        .collect()
}
