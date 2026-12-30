//! The text an edit tool call wrote, kept so the lines it produced can be found in the file later.

use crate::transcript::{first_string, present};
use serde_json::Value;

/// Changes longer than this many characters are not kept; the edit is estimated instead.
pub const CHANGE_MAX_CHARS: usize = 20_000;
const CONTEXT_LINES: usize = 2;

/// A block of text an edit wrote, to be found again in the file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditPiece {
    pub text: String,
    /// Lines before the block in a patch, to tell identical blocks apart.
    pub before: Option<String>,
    /// Lines after the block in a patch.
    pub after: Option<String>,
    /// Every occurrence was replaced (replace_all).
    pub all: bool,
}

/// What an edit tool call wrote.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditChange {
    pub pieces: Vec<EditPiece>,
    /// The pieces are the whole file (a write or a new file).
    pub whole: bool,
    /// The file was deleted.
    pub deleted: bool,
    /// The text that was taken out: one entry for each piece, then those of removals that wrote nothing.
    pub replaced: Vec<String>,
}

fn capped(mut change: EditChange) -> Option<EditChange> {
    let old: usize = change
        .replaced
        .iter()
        .map(|text| text.chars().count())
        .sum();
    if old > CHANGE_MAX_CHARS {
        change.replaced = Vec::new();
    }
    let size: usize = change
        .pieces
        .iter()
        .map(|piece| {
            piece.text.chars().count()
                + piece.before.as_deref().map_or(0, |s| s.chars().count())
                + piece.after.as_deref().map_or(0, |s| s.chars().count())
        })
        .sum();
    (size <= CHANGE_MAX_CHARS).then_some(change)
}

fn is_write_tool(name: &str) -> bool {
    name == "write"
        || name.starts_with("write")
        || name == "create_file"
        || name.contains("replace_editor")
}

/// The change an Edit, MultiEdit, Write or similar tool call makes, from its input.
pub fn change_from_edit(name: &str, input: &Value) -> Option<EditChange> {
    if let Some(content) = present(input, &["content", "file_text"]).and_then(Value::as_str) {
        if is_write_tool(name) {
            let pieces = if content.is_empty() {
                Vec::new()
            } else {
                vec![EditPiece {
                    text: content.to_string(),
                    ..EditPiece::default()
                }]
            };
            return capped(EditChange {
                pieces,
                whole: true,
                ..EditChange::default()
            });
        }
    }
    let all = input.get("replace_all").and_then(Value::as_bool) == Some(true);
    let sources: Vec<&Value> = match input.get("edits").and_then(Value::as_array) {
        Some(items) => items.iter().filter(|item| item.is_object()).collect(),
        None => vec![input],
    };
    let mut pieces = Vec::new();
    let mut replaced = Vec::new();
    let mut removals = Vec::new();
    for source in sources {
        let text = first_string(
            source,
            &["new_string", "newString", "new_str", "new_source"],
        );
        let old = first_string(source, &["old_string", "oldString", "old_str"]);
        if !text.is_empty() {
            pieces.push(EditPiece {
                text: text.to_string(),
                all,
                ..EditPiece::default()
            });
            replaced.push(old.to_string());
        } else if !old.is_empty() {
            removals.push(old.to_string());
        }
    }
    replaced.extend(removals);
    capped(EditChange {
        pieces,
        replaced,
        ..EditChange::default()
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Update,
    Add,
    Delete,
}

#[derive(Default)]
struct Run {
    lines: Vec<String>,
    removed: Vec<String>,
    before: Vec<String>,
}

#[derive(Default)]
struct PatchReader {
    out: Vec<Option<EditChange>>,
    mode: Option<Mode>,
    pieces: Vec<EditPiece>,
    replaced: Vec<String>,
    removals: Vec<String>,
    added: Vec<String>,
    context: Vec<String>,
    run: Option<Run>,
    after: Option<Vec<String>>,
}

impl PatchReader {
    fn start_run(&mut self) -> Run {
        let from = self.context.len().saturating_sub(CONTEXT_LINES);
        Run {
            lines: Vec::new(),
            removed: Vec::new(),
            before: self.context[from..].to_vec(),
        }
    }

    fn close_run(&mut self) {
        if let Some(run) = self.run.take() {
            if run.lines.is_empty() {
                if !run.removed.is_empty() {
                    self.removals.push(run.removed.join("\n"));
                }
            } else {
                self.replaced.push(run.removed.join("\n"));
                self.pieces.push(EditPiece {
                    text: run.lines.join("\n"),
                    before: Some(run.before.join("\n")),
                    after: Some(self.after.clone().unwrap_or_default().join("\n")),
                    all: false,
                });
            }
        }
        self.after = None;
    }

    fn close_file(&mut self) {
        self.close_run();
        match self.mode {
            Some(Mode::Add) => {
                let pieces = if self.added.is_empty() {
                    Vec::new()
                } else {
                    vec![EditPiece {
                        text: self.added.join("\n"),
                        ..EditPiece::default()
                    }]
                };
                self.out.push(capped(EditChange {
                    pieces,
                    whole: true,
                    ..EditChange::default()
                }));
            }
            Some(Mode::Delete) => self.out.push(Some(EditChange {
                deleted: true,
                ..EditChange::default()
            })),
            Some(Mode::Update) => {
                let mut replaced = std::mem::take(&mut self.replaced);
                replaced.append(&mut self.removals);
                self.out.push(capped(EditChange {
                    pieces: std::mem::take(&mut self.pieces),
                    replaced,
                    ..EditChange::default()
                }));
            }
            None => {}
        }
        self.mode = None;
        self.pieces.clear();
        self.replaced.clear();
        self.removals.clear();
        self.added.clear();
        self.context.clear();
    }

    fn header(line: &str) -> Option<(Mode, &str)> {
        let rest = line.strip_prefix("*** ")?;
        let (kind, path) = [
            ("Update", Mode::Update),
            ("Add", Mode::Add),
            ("Delete", Mode::Delete),
        ]
        .into_iter()
        .find_map(|(word, mode)| {
            rest.strip_prefix(word)
                .and_then(|tail| tail.strip_prefix(" File:"))
                .map(|path| (mode, path))
        })?;
        let path = path.trim();
        (!path.is_empty()).then_some((kind, path))
    }

    fn feed(&mut self, line: &str) {
        if let Some((mode, _)) = Self::header(line) {
            self.close_file();
            self.mode = Some(mode);
            return;
        }
        match self.mode {
            None => {}
            _ if line.starts_with("*** ") => {}
            Some(Mode::Add) => {
                if let Some(added) = line.strip_prefix('+') {
                    self.added.push(added.to_string());
                }
            }
            Some(Mode::Update) => self.feed_update(line),
            Some(Mode::Delete) => {}
        }
    }

    fn feed_update(&mut self, line: &str) {
        if line.starts_with("@@") {
            self.close_run();
            self.context.clear();
        } else if line.starts_with('+') && !line.starts_with("+++") {
            if self.run.is_none() || self.after.is_some() {
                self.close_run();
                self.run = Some(self.start_run());
            }
            if let (Some(run), Some(added)) = (self.run.as_mut(), line.get(1..)) {
                run.lines.push(added.to_string());
            }
        } else if line.starts_with('-') && !line.starts_with("---") {
            if self.run.is_some() && self.after.is_some() {
                self.close_run();
            }
            if self.run.is_none() {
                self.run = Some(self.start_run());
            }
            if let (Some(run), Some(removed)) = (self.run.as_mut(), line.get(1..)) {
                run.removed.push(removed.to_string());
            }
        } else {
            let text = line.strip_prefix(' ').unwrap_or(line).to_string();
            if self.run.is_some() {
                let mut after = self.after.take().unwrap_or_default();
                after.push(text.clone());
                after.truncate(CONTEXT_LINES);
                self.after = Some(after);
            }
            self.context.push(text);
        }
    }
}

/// One change per file of an apply_patch body, in the order the files are listed.
pub fn change_from_patch(patch: &str) -> Vec<Option<EditChange>> {
    let mut reader = PatchReader::default();
    for line in patch.lines() {
        reader.feed(line);
    }
    reader.close_file();
    reader.out
}
