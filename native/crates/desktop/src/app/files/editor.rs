//! The editable text, saved text, and syntax language held by each open Files tab.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState};
use dawsha_editor::{Editor, Language, LoadError};
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

/// One loaded Files tab, with its original text for applying `.editorconfig` save rules.
#[derive(Debug, Clone)]
pub struct EditorDocument {
    /// The project-relative path shown on the tab.
    pub path: String,
    /// The editable text, cursor selections, and undo history.
    pub editor: Editor,
    /// The text last read from or saved to disk.
    pub saved_text: String,
    /// The syntax language selected from the file name.
    pub language: Language,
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
        Ok(Self {
            path: path.to_string(),
            editor,
            saved_text,
            language: dawsha_editor::language_for_path(path),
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
}

pub(crate) fn active_document_mut(state: &mut FilesState) -> Option<&mut EditorDocument> {
    let index = state.active?;
    let path = state.tabs.get(index)?.path.clone();
    state.editors.get_mut(&path)
}

/// Routes a keyboard event to the active editor only when a Files editor tab has focus.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    if app.layout != crate::app::Layout::Files || !app.files.editor_focus {
        return None;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return Some(Task::none());
    };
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
    let document = active_document_mut(&mut app.files)?;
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
                        iced::clipboard::write(content)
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
            let rules = dawsha_editor::IndentRules::default();
            let edit = dawsha_editor::outdent(
                document.editor.buffer(),
                document.editor.selections(),
                &rules,
            );
            let _ = document.editor.apply(edit);
        }
        Key::Named(Named::Tab) => {
            let rules = dawsha_editor::IndentRules::default();
            let edit = dawsha_editor::indent(
                document.editor.buffer(),
                document.editor.selections(),
                &rules,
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
        Key::Named(Named::PageUp) => move_page(document, -1, shift),
        Key::Named(Named::PageDown) => move_page(document, 1, shift),
        Key::Character(value) if !control && !alt && !value.chars().all(char::is_control) => {
            let _ = document.editor.insert_text(value);
        }
        _ => return None,
    }
    Some(Task::none())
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

fn move_page(document: &mut EditorDocument, direction: isize, extend: bool) {
    for _ in 0..20 {
        document.editor.move_cursors(
            if direction < 0 {
                dawsha_editor::Motion::Up
            } else {
                dawsha_editor::Motion::Down
            },
            extend,
        );
    }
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
