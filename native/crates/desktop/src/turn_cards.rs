//! The cards under a chat reply: which files each reply changed, a file's diff as rows, and the commit message offered.

use dawsha_chat::{Change, Turn};
use regex::Regex;

/// A diff longer than this many rows shows only its first rows until it is opened.
pub const DIFF_FOLD: usize = 40;
const DIFF_MAX_ROWS: usize = 2_000;
const LINE_CHARS: usize = 300;
const SUBJECT_MAX: usize = 72;
/// A file saved this long after the reply was written still counts as part of the reply.
pub const EDIT_SLACK_MS: f64 = 3_000.0;

/// One file a reply changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// The path as the log named it.
    pub path: String,
    /// `M`, `A` or `D`.
    pub status: char,
    /// Lines added.
    pub added: u64,
    /// Lines removed.
    pub removed: u64,
}

/// What one reply changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnSummary {
    /// The user message the reply answers; its checkpoint is filed under this.
    pub key: String,
    /// The turn the card stands under.
    pub reply: usize,
    /// The files, in the order they were first changed.
    pub files: Vec<FileChange>,
    /// What the user asked.
    pub request: String,
    /// The reply's text.
    pub answer: String,
    /// When the reply was written.
    pub replied_at: Option<i64>,
}

impl TurnSummary {
    /// Lines added over all files.
    pub fn added(&self) -> u64 {
        self.files.iter().map(|file| file.added).sum()
    }

    /// Lines removed over all files.
    pub fn removed(&self) -> u64 {
        self.files.iter().map(|file| file.removed).sum()
    }
}

#[derive(Default)]
struct Open {
    key: String,
    request: String,
    files: Vec<FileChange>,
    reply: Option<(usize, String, Option<i64>)>,
}

impl Open {
    fn finish(self, out: &mut Vec<TurnSummary>) {
        let Some((reply, answer, replied_at)) = self.reply else {
            return;
        };
        if self.files.is_empty() {
            return;
        }
        let key = if self.key.is_empty() {
            format!("r{reply}")
        } else {
            self.key
        };
        out.push(TurnSummary {
            key,
            reply,
            files: self.files,
            request: self.request,
            answer,
            replied_at,
        });
    }
}

/// Groups the edits of each user turn and attaches them to that turn's last reply.
pub fn summaries(turns: &[Turn]) -> Vec<TurnSummary> {
    let mut out = Vec::new();
    let mut open = Open::default();
    for (index, turn) in turns.iter().enumerate() {
        if turn.role == "user" {
            std::mem::take(&mut open).finish(&mut out);
            open.key.clone_from(&turn.id);
            open.request.clone_from(&turn.text);
        } else if turn.role == "assistant" {
            open.reply = Some((index, turn.text.clone(), turn.at));
        } else if let Some(call) = turn.tool.as_ref().filter(|call| call.done && !call.failed) {
            if let (Some(path), Some(change)) = (&call.path, call.change) {
                add(&mut open.files, path, change, call.added, call.removed);
            }
        }
    }
    open.finish(&mut out);
    out
}

fn add(files: &mut Vec<FileChange>, path: &str, change: Change, added: u64, removed: u64) {
    let status = match change {
        Change::Delete => 'D',
        Change::Create => 'A',
        Change::Edit => 'M',
    };
    match files.iter_mut().find(|file| file.path == path) {
        Some(file) => {
            file.status = match (status, file.status) {
                ('D', _) => 'D',
                (_, 'A') => 'A',
                (next, _) => next,
            };
            file.added += added;
            file.removed += removed;
        }
        None => files.push(FileChange {
            path: path.to_string(),
            status,
            added,
            removed,
        }),
    }
}

/// What a diff row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A hunk header.
    Hunk,
    /// An added line.
    Add,
    /// A removed line.
    Del,
    /// An unchanged line.
    Context,
}

/// One row of a file's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRow {
    pub kind: RowKind,
    /// Line number before the reply.
    pub old: Option<u64>,
    /// Line number now.
    pub new: Option<u64>,
    pub text: String,
}

fn cut(text: &str) -> String {
    if text.chars().count() <= LINE_CHARS {
        return text.to_string();
    }
    let head: String = text.chars().take(LINE_CHARS).collect();
    format!("{head}…")
}

fn hunk_start(line: &str) -> Option<(u64, u64, &str)> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, label) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let first = |range: &str| range.split(',').next()?.parse::<u64>().ok();
    Some((first(old)?, first(new)?, label.trim()))
}

/// Unified diff text as rows; headers before the first hunk are dropped.
pub fn diff_rows(text: &str) -> Vec<DiffRow> {
    let mut rows = Vec::new();
    let (mut old, mut new, mut inside) = (0_u64, 0_u64, false);
    for raw in text.lines() {
        if rows.len() >= DIFF_MAX_ROWS {
            break;
        }
        if let Some((from, to, label)) = hunk_start(raw) {
            (old, new, inside) = (from, to, true);
            let words = if label.is_empty() {
                format!("@@ -{from} +{to} @@")
            } else {
                format!("@@ {} @@", cut(label))
            };
            rows.push(DiffRow {
                kind: RowKind::Hunk,
                old: None,
                new: None,
                text: words,
            });
            continue;
        }
        let Some(mark) = raw.chars().next().filter(|_| inside) else {
            continue;
        };
        let (kind, before, after) = match mark {
            '+' => (RowKind::Add, None, Some(new)),
            '-' => (RowKind::Del, Some(old), None),
            ' ' => (RowKind::Context, Some(old), Some(new)),
            _ => continue,
        };
        old += u64::from(before.is_some());
        new += u64::from(after.is_some());
        rows.push(DiffRow {
            kind,
            old: before,
            new: after,
            text: cut(raw.get(1..).unwrap_or("")),
        });
    }
    rows
}

fn has_word(text: &str, pattern: &str) -> bool {
    Regex::new(&format!(r"(?i)\b({pattern})\b")).is_ok_and(|found| found.is_match(text))
}

fn commit_type(request: &str) -> &'static str {
    let feat = "add|adds|added|implement|create|introduce|support|new|build";
    if has_word(
        request,
        "fix|fixes|fixed|bug|error|crash|broken|wrong|regression|issue|fail|failing",
    ) {
        "fix"
    } else if has_word(request, "perf|performance|faster|speed|slow|optimi[sz]e") {
        "perf"
    } else if has_word(
        request,
        "refactor|tidy|rename|clean ?up|restructure|simplify|extract|move",
    ) {
        "refactor"
    } else if has_word(request, "docs?|readme|changelog|documentation|comment")
        && !has_word(request, feat)
    {
        "docs"
    } else if has_word(request, "tests?|spec|coverage") && !has_word(request, feat) {
        "test"
    } else if has_word(request, feat) {
        "feat"
    } else {
        "chore"
    }
}

fn tidy(text: &str) -> String {
    let line = text
        .lines()
        .map(|line| {
            line.trim_start_matches(['#', '>', '*', '-', '`', ' '])
                .trim()
        })
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .replace('`', "");
    let mut line = line.as_str();
    let prelude = Regex::new(
        r"(?i)^(?:sure|okay|ok|done|great|alright|all set|i(?:'ve| have| will|'ll)|let me|here(?:'s| is))[,.:!]?\s+",
    );
    if let Ok(prelude) = prelude {
        for _ in 0..2 {
            if let Some(found) = prelude.find(line) {
                line = line.get(found.end()..).unwrap_or("");
            }
        }
    }
    let sentence = [". ", "! ", "? "]
        .iter()
        .filter_map(|mark| line.find(mark))
        .min()
        .and_then(|at| line.get(..at))
        .unwrap_or(line);
    let sentence = sentence.trim_end_matches(['.', ':', '!', ' ', '\t']);
    let mut chars = sentence.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

fn shortened(text: &str) -> String {
    if text.chars().count() <= SUBJECT_MAX {
        return text.to_string();
    }
    let head: String = text.chars().take(SUBJECT_MAX - 1).collect();
    let cut = head
        .rfind(' ')
        .filter(|at| *at > 30)
        .and_then(|at| head.get(..at))
        .unwrap_or(&head);
    format!("{}…", cut.trim_end())
}

/// A conventional-commit subject from the request and the first line of the reply.
pub fn suggest_message(request: &str, answer: &str) -> String {
    let kind = commit_type(if request.is_empty() { answer } else { request });
    let (from_answer, from_request) = (tidy(answer), tidy(request));
    let usable = |text: &str| (8..=90).contains(&text.chars().count());
    let subject = [&from_answer, &from_request]
        .into_iter()
        .find(|text| usable(text))
        .or_else(|| {
            [&from_answer, &from_request]
                .into_iter()
                .find(|text| !text.is_empty())
        })
        .map_or("update files", String::as_str);
    format!("{kind}: {}", shortened(subject))
}
