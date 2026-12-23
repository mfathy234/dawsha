//! The change a tool call made, as numbered and coloured lines, read once from the agent's log.

use serde_json::Value;
use std::sync::Arc;

/// The most lines a change keeps.
pub const DIFF_LINES_MAX: usize = 400;
const LINE_CHARS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Add,
    Del,
    Context,
    /// Between two hunks.
    Gap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    /// The line in the new file, or in the old one for a removed line.
    pub number: Option<u64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolDiff {
    pub lines: Arc<[DiffLine]>,
    /// Lines left out to keep the row small.
    pub more: usize,
}

/// Collects lines up to the cap and counts the rest.
#[derive(Default)]
struct Lines {
    kept: Vec<DiffLine>,
    more: usize,
}

impl Lines {
    fn push(&mut self, kind: LineKind, number: Option<u64>, text: &str) {
        if self.kept.len() == DIFF_LINES_MAX {
            self.more += 1;
            return;
        }
        let text = match text.char_indices().nth(LINE_CHARS) {
            Some((end, _)) => format!("{}…", &text[..end]),
            None => text.to_string(),
        };
        self.kept.push(DiffLine { kind, number, text });
    }

    fn gap(&mut self) {
        if !self.kept.is_empty() {
            self.push(LineKind::Gap, None, "");
        }
    }

    /// One marked line of a hunk, moving the old and new line numbers on.
    fn marked(&mut self, line: &str, old: &mut Option<u64>, new: &mut Option<u64>) {
        let mut rest = line.chars();
        let mark = rest.next();
        let text = rest.as_str();
        let step = |number: &mut Option<u64>| *number = number.map(|n| n.saturating_add(1));
        match mark {
            Some('-') => {
                self.push(LineKind::Del, *old, text);
                step(old);
            }
            Some('+') => {
                self.push(LineKind::Add, *new, text);
                step(new);
            }
            _ => {
                self.push(LineKind::Context, *new, text);
                step(new);
                step(old);
            }
        }
    }

    fn done(self) -> Option<ToolDiff> {
        (!self.kept.is_empty()).then(|| ToolDiff {
            lines: self.kept.into(),
            more: self.more,
        })
    }
}

/// The start lines of a `@@ -3,4 +3,5 @@` header.
fn hunk_starts(line: &str) -> Option<(u64, u64)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let start = |range: &str| range.split(',').next()?.parse().ok();
    Some((start(old)?, start(new)?))
}

/// A unified diff, as Codex writes it.
pub(crate) fn from_unified(text: &str) -> Option<ToolDiff> {
    let mut lines = Lines::default();
    let (mut old, mut new) = (None, None);
    let mut in_hunk = false;
    for line in text.lines() {
        if let Some((from, to)) = hunk_starts(line) {
            lines.gap();
            (old, new) = (Some(from), Some(to));
            in_hunk = true;
            continue;
        }
        let header = !in_hunk && (line.starts_with("+++") || line.starts_with("---"));
        if !header && line.starts_with(['+', '-', ' ']) {
            lines.marked(line, &mut old, &mut new);
        }
    }
    lines.done()
}

/// Claude's `structuredPatch`: hunks with their start lines.
pub(crate) fn from_patch(patch: &Value) -> Option<ToolDiff> {
    let mut lines = Lines::default();
    for hunk in patch.as_array()? {
        let marked = hunk.get("lines").and_then(Value::as_array);
        let Some(marked) = marked.filter(|marked| !marked.is_empty()) else {
            continue;
        };
        lines.gap();
        let start = |key: &str| hunk.get(key).and_then(Value::as_u64);
        let (mut old, mut new) = (start("oldStart"), start("newStart"));
        for line in marked.iter().filter_map(Value::as_str) {
            lines.marked(line, &mut old, &mut new);
        }
    }
    lines.done()
}

/// The whole of a written or removed file, every line with the same mark and no numbers.
pub(crate) fn from_whole(kind: LineKind, content: &str) -> Option<ToolDiff> {
    let mut lines = Lines::default();
    for line in content.lines() {
        lines.push(kind, None, line);
    }
    lines.done()
}

/// What an edit call asks for, shown until its result brings numbered hunks.
pub(crate) fn from_input(input: &Value) -> Option<ToolDiff> {
    let text = |value: &Value, key: &str, other: &str| {
        let found = value.get(key).or_else(|| value.get(other));
        found.and_then(Value::as_str).unwrap_or("").to_string()
    };
    let whole = text(input, "content", "file_text");
    if !whole.is_empty() {
        return from_whole(LineKind::Add, &whole);
    }
    let pairs = match input.get("edits").and_then(Value::as_array) {
        Some(edits) => edits.iter().collect(),
        None => vec![input],
    };
    let mut lines = Lines::default();
    for pair in pairs {
        for line in text(pair, "old_string", "old_str").lines() {
            lines.push(LineKind::Del, None, line);
        }
        for line in text(pair, "new_string", "new_str").lines() {
            lines.push(LineKind::Add, None, line);
        }
    }
    lines.done()
}
