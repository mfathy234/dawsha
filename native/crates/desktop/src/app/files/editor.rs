//! The editable text, saved text, and syntax language held by each open Files tab.

use crate::app::{App, Msg};
use crate::files_load::DiskStamp;
use crate::files_ui::{FilesMsg, FilesState};
use dawsha_editor::{Editor, Language, LoadError};
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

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
        if alt {
            let mut selections = self.editor.selections().items().to_vec();
            selections.push(dawsha_editor::Selection::cursor(offset));
            let primary = selections.len().saturating_sub(1);
            self.editor
                .set_selections(dawsha_editor::Selections::from_list(selections, primary));
            return;
        }
        if click == PointerClick::Single && shift {
            let anchor = self.editor.selections().primary().anchor;
            self.editor
                .set_selections(dawsha_editor::Selections::single(
                    dawsha_editor::Selection {
                        anchor,
                        head: offset,
                    },
                ));
            return;
        }
        self.editor
            .set_selections(dawsha_editor::Selections::at(offset));
        match click {
            PointerClick::Single => {}
            PointerClick::Double => self.editor.select_word(),
            PointerClick::Triple => self.editor.select_line(),
        }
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

/// Returns the visible whole-line count, bounded by the document's line count.
pub fn visible_line_count(viewport_height: f32, line_height: f32, document_lines: usize) -> usize {
    let line_height = line_height.max(1.0);
    let mut visible = 0;
    let mut covered = 0.0;
    while covered < viewport_height.max(line_height) && visible < document_lines.max(1) {
        covered += line_height;
        visible += 1;
    }
    visible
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

/// Routes a keyboard event to the active editor only when a Files editor tab has focus.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    if app.layout != crate::app::Layout::Files {
        return None;
    }
    if let keyboard::Event::ModifiersChanged(modifiers) = event {
        app.files.editor_modifiers = *modifiers;
        return app.files.editor_focus.then_some(Task::none());
    }
    if let keyboard::Event::KeyPressed { key, modifiers, .. } = event {
        if modifiers.control()
            && !modifiers.alt()
            && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("p"))
        {
            return Some(Task::done(Msg::Files(FilesMsg::FocusFileFilter)));
        }
    }
    if let keyboard::Event::KeyPressed { key, modifiers, .. } = event {
        if let Some(task) = super::row_menu::key(app, key, *modifiers) {
            return Some(task);
        }
    }
    if !app.files.editor_focus {
        return None;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return Some(Task::none());
    };
    if modifiers.alt() && !modifiers.control() && !modifiers.shift() {
        match key {
            Key::Named(Named::ArrowLeft) => {
                return Some(Task::done(Msg::Files(FilesMsg::NavigationBack)));
            }
            Key::Named(Named::ArrowRight) => {
                return Some(Task::done(Msg::Files(FilesMsg::NavigationForward)));
            }
            _ => {}
        }
    }
    if let Key::Named(Named::F12) = key {
        return Some(Task::done(Msg::Files(FilesMsg::NavigationGo(
            if modifiers.shift() {
                dawsha_lsp::nav_client::NavQuery::References
            } else {
                dawsha_lsp::nav_client::NavQuery::Definition
            },
        ))));
    }
    if let Key::Named(Named::F2) = key {
        return Some(Task::done(Msg::Files(FilesMsg::NavigationRenameStart)));
    }
    if modifiers.control()
        && !modifiers.alt()
        && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("k"))
    {
        app.files.nav_ctrl_k = true;
        return Some(Task::none());
    }
    if app.files.nav_ctrl_k {
        app.files.nav_ctrl_k = false;
        if modifiers.control()
            && !modifiers.alt()
            && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("i"))
        {
            return Some(Task::done(Msg::Files(FilesMsg::NavigationHover)));
        }
    }
    if modifiers.control()
        && modifiers.shift()
        && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("h"))
    {
        return Some(Task::done(Msg::Files(FilesMsg::NavigationCalls(
            dawsha_lsp::nav_extras::CallDirection::Incoming,
        ))));
    }
    if modifiers.control()
        && !modifiers.alt()
        && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("f"))
    {
        app.files.find_open = true;
        return Some(Task::none());
    }
    if app.files.find_open {
        if matches!(key, Key::Named(Named::Escape)) {
            app.files.find_open = false;
        } else if matches!(key, Key::Named(Named::Enter)) {
            return Some(Task::done(Msg::Files(FilesMsg::FindNext)));
        }
        return Some(Task::none());
    }
    if matches!(key, Key::Character(value) if !modifiers.control() && !modifiers.alt() && !value.chars().all(char::is_control))
    {
        app.files.last_editor_input = Some(std::time::Instant::now());
    }
    let line_height = crate::ui::code_layout::line_height(app.settings.font_size);
    let estimate = (app.window.height - 180.0).max(line_height);
    let viewport_height = app.files.editor_viewport_height.max(estimate);
    let document_lines = app
        .files
        .active
        .and_then(|index| app.files.tabs.get(index))
        .and_then(|tab| app.files.editors.get(&tab.path))
        .map_or(1, |document| document.editor.buffer().line_count());
    let page_lines = visible_line_count(viewport_height, line_height, document_lines);
    let document = active_document_for_reading(&mut app.files)?;
    if document.read_only && read_only_edit_key(key, *modifiers) {
        app.files.notice = Some("This file is read-only.".to_string());
        return Some(Task::none());
    }
    let indent = document.indent_rules.clone();
    let control = modifiers.control();
    let shift = modifiers.shift();
    let alt = modifiers.alt();
    if control && !alt {
        if let Key::Character(character) = key {
            match character.to_lowercase().as_str() {
                "s" if !shift => return Some(Task::done(Msg::Files(FilesMsg::SaveActive))),
                "a" if !shift => document.editor.select_all(),
                "z" if shift => {
                    let _ = document.editor.redo();
                }
                "z" => {
                    let _ = document.editor.undo();
                }
                "y" => {
                    let _ = document.editor.redo();
                }
                "d" if !shift => document.editor.add_selection_to_next_find_match(),
                "l" if shift => document.editor.select_all_occurrences(),
                "/" => {
                    let edit = dawsha_editor::lines::toggle_comment(
                        document.editor.buffer(),
                        document.editor.selections(),
                        document.language,
                    );
                    let _ = document.editor.apply(edit);
                }
                "c" | "x" if !shift => {
                    let content = selected_text(document);
                    if character.eq_ignore_ascii_case("x") {
                        let _ = document.editor.delete_backward();
                    }
                    return Some(if content.is_empty() {
                        Task::none()
                    } else {
                        crate::app::clips::copied(app, content)
                    });
                }
                "v" if !shift => {
                    return Some(iced::clipboard::read().map(|text| {
                        text.map_or_else(
                            || Msg::Files(FilesMsg::EditorPaste(String::new())),
                            |value| Msg::Files(FilesMsg::EditorPaste(value)),
                        )
                    }))
                }
                _ => return None,
            }
            return Some(Task::none());
        }
    }
    match key {
        Key::Named(Named::Backspace) => {
            let _ = document.editor.delete_backward();
        }
        Key::Named(Named::Delete) => {
            let _ = document.editor.delete_forward();
        }
        Key::Named(Named::Enter) => {
            let _ = document.editor.insert_text("\n");
        }
        Key::Named(Named::Tab) if shift => {
            let edit = dawsha_editor::outdent(
                document.editor.buffer(),
                document.editor.selections(),
                &indent,
            );
            let _ = document.editor.apply(edit);
        }
        Key::Named(Named::Tab) => {
            let edit = dawsha_editor::indent(
                document.editor.buffer(),
                document.editor.selections(),
                &indent,
            );
            let _ = document.editor.apply(edit);
        }
        Key::Named(Named::ArrowLeft) => document.editor.move_cursors(
            if control {
                dawsha_editor::Motion::WordLeft
            } else {
                dawsha_editor::Motion::Left
            },
            shift,
        ),
        Key::Named(Named::ArrowRight) => document.editor.move_cursors(
            if control {
                dawsha_editor::Motion::WordRight
            } else {
                dawsha_editor::Motion::Right
            },
            shift,
        ),
        Key::Named(Named::ArrowUp) if alt && shift => apply_line_command(document, true, true),
        Key::Named(Named::ArrowDown) if alt && shift => apply_line_command(document, true, false),
        Key::Named(Named::ArrowUp) if alt => apply_line_command(document, false, true),
        Key::Named(Named::ArrowDown) if alt => apply_line_command(document, false, false),
        Key::Named(Named::ArrowUp) => document
            .editor
            .move_cursors(dawsha_editor::Motion::Up, shift),
        Key::Named(Named::ArrowDown) => document
            .editor
            .move_cursors(dawsha_editor::Motion::Down, shift),
        Key::Named(Named::Home) => document.editor.move_cursors(
            if control {
                dawsha_editor::Motion::DocumentStart
            } else {
                dawsha_editor::Motion::Home
            },
            shift,
        ),
        Key::Named(Named::End) => document.editor.move_cursors(
            if control {
                dawsha_editor::Motion::DocumentEnd
            } else {
                dawsha_editor::Motion::End
            },
            shift,
        ),
        Key::Named(Named::PageUp) => document.move_page(-1, page_lines, shift),
        Key::Named(Named::PageDown) => document.move_page(1, page_lines, shift),
        Key::Character(value) if !control && !alt && !value.chars().all(char::is_control) => {
            let _ = document.editor.insert_text(value);
        }
        _ => return None,
    }
    Some(Task::none())
}

fn read_only_edit_key(key: &Key, modifiers: keyboard::Modifiers) -> bool {
    if modifiers.control() && !modifiers.alt() {
        return matches!(key, Key::Character(value) if matches!(value.to_lowercase().as_str(), "s" | "z" | "y" | "x" | "v" | "/"));
    }
    match key {
        Key::Named(Named::Backspace | Named::Delete | Named::Enter | Named::Tab) => true,
        Key::Named(Named::ArrowUp | Named::ArrowDown) if modifiers.alt() && modifiers.shift() => {
            true
        }
        Key::Character(value) => !modifiers.alt() && !value.chars().all(char::is_control),
        _ => false,
    }
}

fn apply_line_command(document: &mut EditorDocument, duplicate: bool, down: bool) {
    let edit = if duplicate {
        dawsha_editor::lines::duplicate_lines(
            document.editor.buffer(),
            document.editor.selections(),
            down,
        )
    } else {
        dawsha_editor::lines::move_lines(
            document.editor.buffer(),
            document.editor.selections(),
            down,
        )
    };
    let _ = document.editor.apply(edit);
}

fn selected_text(document: &EditorDocument) -> String {
    document
        .editor
        .selections()
        .items()
        .iter()
        .map(|selection| {
            document
                .editor
                .buffer()
                .slice(selection.start(), selection.end())
        })
        .collect::<Vec<_>>()
        .join("\n")
}
