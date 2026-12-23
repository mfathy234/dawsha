//! The text of one code editor, and the mark at its JSON error.

use crate::ui::code_editor::{Decoration, DocumentView, Marks, RangeMark};
use dawsha_editor::{Editor, Language};
use serde_json::Value;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The text of one editor. It is exactly what save and send use.
#[derive(Debug, Clone)]
pub struct CodeField {
    pub(super) key: String,
    pub editor: Editor,
    pub view: DocumentView,
    pub language: Language,
}

impl Default for CodeField {
    fn default() -> Self {
        Self {
            key: String::new(),
            editor: Editor::from_text(""),
            view: DocumentView::default(),
            language: Language::Plain,
        }
    }
}

impl CodeField {
    /// The text as typed, with the line endings it came with.
    pub fn text(&self) -> String {
        String::from_utf8(self.editor.to_bytes()).unwrap_or_else(|_| self.editor.text())
    }

    /// Shows `text`. Another `key` starts a new history; the same one keeps it, so the change can be undone.
    pub(in crate::app) fn set(&mut self, key: String, language: Language, text: &str) {
        self.language = language;
        if self.key == key {
            self.replace(text);
            return;
        }
        *self = Self {
            key,
            editor: Editor::from_bytes(text.as_bytes()).unwrap_or_else(|_| Editor::from_text(text)),
            view: DocumentView::default(),
            language,
        };
    }

    /// Changes the whole text as one step that can be undone.
    pub(in crate::app) fn replace(&mut self, text: &str) {
        if self.text() == text {
            return;
        }
        self.editor.select_all();
        let _ = self
            .editor
            .insert_text(&dawsha_editor::buffer::normalise_inserted(text));
    }

    /// The JSON error at its place, worked out once for each text.
    pub fn marks(&self) -> Arc<Marks> {
        let buffer = self.editor.buffer();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (
            buffer.id(),
            buffer.revision(),
            self.language == Language::Json,
        )
            .hash(&mut hasher);
        self.view.marks(hasher.finish(), || {
            let mut marks = Marks::default();
            if self.language == Language::Json {
                marks.ranges.extend(json_problem(&self.editor));
            }
            marks
        })
    }
}

fn json_problem(editor: &Editor) -> Option<RangeMark> {
    let buffer = editor.buffer();
    let text = buffer.text();
    if text.trim().is_empty() {
        return None;
    }
    let error = serde_json::from_str::<Value>(&text).err()?;
    let line = error.line().saturating_sub(1);
    let start = buffer.line_start(line)?;
    let row = buffer.line(line).unwrap_or_default();
    let column = row
        .char_indices()
        .take_while(|(byte, _)| *byte + 1 < error.column())
        .count();
    let at = (start + column).min(buffer.len_chars().saturating_sub(1));
    Some(RangeMark {
        range: at..at + 1,
        kind: Decoration::Error,
        hover: Some(error.to_string()),
    })
}
