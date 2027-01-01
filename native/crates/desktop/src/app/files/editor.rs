//! The editable text, saved text, and syntax language held by each open Files tab.

use crate::files_load::DiskStamp;
use crate::files_ui::FilesState;
use dawsha_editor::{Editor, Language, LoadError};

/// The click count inferred from consecutive presses at the same editor position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerClick {
    /// Place a caret at the clicked position.
    Single,
    /// Select the word under the clicked position.
    Double,
    /// Select the full line under the clicked position.
    Triple,
}

/// What happened on disk to an open file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskNotice {
    Changed,
    Deleted,
}

/// One loaded Files tab, with its original text for applying `.editorconfig` save rules.
#[derive(Debug, Clone)]
pub struct EditorDocument {
    /// The project-relative path shown on the tab.
    pub path: String,
    /// The editable text, cursor selections, and undo history.
    pub editor: Editor,
    /// Encoding used to read and write this tab.
    pub encoding: String,
    /// Whether the opened file had a byte-order mark.
    pub bom: bool,
    /// Indentation rules resolved from the project when this document opened.
    pub indent_rules: dawsha_editor::IndentRules,
    /// Whether this tab only shows a bounded head of a large file.
    pub read_only: bool,
    /// Whether the visible text leaves the rest of the file out.
    pub truncated: bool,
    /// The text last read from or saved to disk.
    pub saved_text: String,
    /// The syntax language selected from the file name.
    pub language: Language,
    /// The file as it was last read or written.
    pub disk: DiskStamp,
    /// A change on disk the user has not settled.
    pub notice: Option<DiskNotice>,
    /// True while a save of this document runs.
    pub saving: bool,
    /// Scroll, folds and colours, kept between redraws.
    pub view: crate::ui::code_editor::DocumentView,
}

impl EditorDocument {
    /// Loads a text file's bytes into a document and chooses syntax from its project-relative path.
    pub fn from_bytes(bytes: &[u8], path: &str) -> Result<Self, LoadError> {
        let editor = Editor::from_bytes(bytes)?;
        let decoded = dawsha_editor::document::decode(bytes)?;
        let mut endings = decoded.line_endings.iter();
        let mut saved_text = String::with_capacity(decoded.text.len());
        for character in decoded.text.chars() {
            if character == '\n' {
                saved_text.push_str(
                    endings
                        .next()
                        .copied()
                        .unwrap_or(decoded.line_ending)
                        .as_str(),
                );
            } else {
                saved_text.push(character);
            }
        }
        let encoding = match editor.encoding() {
            dawsha_editor::document::Encoding::Utf8 => "utf8",
            dawsha_editor::document::Encoding::Utf8Bom => "utf8bom",
            dawsha_editor::document::Encoding::Utf16Le => "utf16le",
            dawsha_editor::document::Encoding::Utf16Be => "utf16be",
        };
        Ok(Self {
            path: path.to_string(),
            editor,
            encoding: encoding.to_string(),
            bom: bytes.starts_with(&[0xef, 0xbb, 0xbf])
                || bytes.starts_with(&[0xff, 0xfe])
                || bytes.starts_with(&[0xfe, 0xff]),
            indent_rules: dawsha_editor::IndentRules::default(),
            read_only: false,
            truncated: false,
            saved_text,
            language: dawsha_editor::language_for_path(path),
            disk: DiskStamp::of(bytes),
            notice: None,
            saving: false,
            view: Default::default(),
        })
    }

    /// Loads bytes using a selected encoding while retaining their original line endings for saving.
    pub fn from_encoded_bytes(bytes: &[u8], path: &str, encoding: &str) -> Result<Self, String> {
        let text = crate::file_encoding::decode(bytes, encoding)?;
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        Ok(Self {
            path: path.to_string(),
            editor: Editor::from_text(&normalized),
            encoding: encoding.to_string(),
            bom: bytes.starts_with(&[0xef, 0xbb, 0xbf])
                || bytes.starts_with(&[0xff, 0xfe])
                || bytes.starts_with(&[0xfe, 0xff]),
            indent_rules: dawsha_editor::IndentRules::default(),
            read_only: false,
            truncated: false,
            saved_text: text,
            language: dawsha_editor::language_for_path(path),
            disk: DiskStamp::of(bytes),
            notice: None,
            saving: false,
            view: Default::default(),
        })
    }

    /// Returns whether the editor text differs from the last saved version.
    pub fn is_dirty(&self) -> bool {
        self.editor.is_dirty()
    }

    /// Marks the current editor contents as the saved version.
    pub fn mark_saved(&mut self) {
        self.saved_text = self.editor.text();
        self.editor.mark_saved();
    }

    /// Applies Monaco-style single, double, triple, additive, or extending pointer selection.
    pub fn pointer_click(&mut self, offset: usize, click: PointerClick, alt: bool, shift: bool) {
        pointer_select(&mut self.editor, offset, click, alt, shift);
    }

    /// Moves each cursor by one visible page while keeping its horizontal goal and optional selection anchor.
    pub fn move_page(&mut self, direction: isize, visible_lines: usize, extend: bool) {
        let motion = if direction < 0 {
            dawsha_editor::Motion::Up
        } else {
            dawsha_editor::Motion::Down
        };
        for _ in 0..visible_lines.max(1) {
            self.editor.move_cursors(motion, extend);
        }
    }
}

/// What a press at `offset` selects.
pub(in crate::app) fn pointer_select(
    editor: &mut Editor,
    offset: usize,
    click: PointerClick,
    alt: bool,
    shift: bool,
) {
    if alt {
        let mut selections = editor.selections().items().to_vec();
        selections.push(dawsha_editor::Selection::cursor(offset));
        let primary = selections.len().saturating_sub(1);
        editor.set_selections(dawsha_editor::Selections::from_list(selections, primary));
        return;
    }
    if click == PointerClick::Single && shift {
        let anchor = editor.selections().primary().anchor;
        editor.set_selections(dawsha_editor::Selections::single(
            dawsha_editor::Selection {
                anchor,
                head: offset,
            },
        ));
        return;
    }
    editor.set_selections(dawsha_editor::Selections::at(offset));
    match click {
        PointerClick::Single => {}
        PointerClick::Double => editor.select_word(),
        PointerClick::Triple => editor.select_line(),
    }
}

/// Maps editor-local pointer coordinates to a character offset after applying the vertical scroll position.
pub fn map_pointer_offset(
    buffer: &dawsha_editor::Buffer,
    point: iced::Point,
    font_size: f32,
    scroll_offset: f32,
) -> usize {
    let line_height = crate::ui::code_layout::line_height(font_size);
    let mut y = (point.y + scroll_offset.max(0.0) - crate::ui::code_layout::PAD_TOP).max(0.0);
    let mut line = 0;
    while y >= line_height && line + 1 < buffer.line_count() {
        y -= line_height;
        line += 1;
    }
    let text = buffer.line(line).unwrap_or_default();
    let x = (point.x - crate::ui::code_layout::TEXT_LEFT).max(0.0);
    let column = crate::ui::code_layout::column_at_x(&text, x, font_size);
    buffer.offset_of(dawsha_editor::Position { line, column })
}

pub(crate) fn active_document_for_reading(state: &mut FilesState) -> Option<&mut EditorDocument> {
    let index = state.active?;
    let path = state.tabs.get(index)?.path.clone();
    state.editors.get_mut(&path)
}

/// Returns the active document when editing is allowed, otherwise leaves a visible read-only notice.
pub(crate) fn active_document_for_editing(state: &mut FilesState) -> Option<&mut EditorDocument> {
    let index = state.active?;
    let path = state.tabs.get(index)?.path.clone();
    if state
        .editors
        .get(&path)
        .is_some_and(|document| document.read_only)
    {
        state.notice = Some("This file is read-only.".to_string());
        return None;
    }
    state.editors.get_mut(&path)
}

pub(in crate::app) use super::editor_keys::keeps_on_mac;
pub(crate) use super::editor_keys::key;
pub use super::editor_keys::typed_text;
