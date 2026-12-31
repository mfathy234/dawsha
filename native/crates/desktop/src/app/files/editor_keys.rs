//! The keys of the focused editor.

use super::editor::active_document_for_reading;
use super::editor_actions::{self, find_field, EditorMsg};
use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::ui::code_editor::DocumentView;
use dawsha_editor::{Editor, IndentRules, Language, Motion, Selection, Selections};
use dawsha_lsp::nav_client::NavQuery;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::Task;

/// The text a key press types: what the layout produced, so Shift, Caps Lock, AltGr and Arabic come through.
pub fn typed_text(text: Option<&str>, modifiers: Modifiers) -> Option<&str> {
    let text = text.filter(|text| !text.is_empty() && !text.chars().any(char::is_control))?;
    // Option types characters on a Mac, such as [ and @ on a German keyboard.
    let option = cfg!(target_os = "macos") && modifiers.alt();
    let shortcut = modifiers.control() != modifiers.alt() && !option || modifiers.logo();
    (!shortcut).then_some(text)
}

fn is_mac_replace(latin: Option<char>, modifiers: Modifiers) -> bool {
    modifiers.macos_command() && modifiers.alt() && !modifiers.shift() && latin == Some('f')
}

/// Whether the focused editor keeps a press that is also a command's on a Mac: Option with an arrow moves by a word.
pub(in crate::app) fn keeps_on_mac(key: &Key, modifiers: Modifiers) -> bool {
    let word = matches!(key, Key::Named(Named::ArrowLeft | Named::ArrowRight))
        && modifiers.alt()
        && !modifiers.control();
    let latin = match key.as_ref() {
        Key::Character(value) => value.chars().next(),
        _ => None,
    };
    cfg!(target_os = "macos") && word || is_mac_replace(latin, modifiers)
}

fn send(message: FilesMsg) -> Option<Task<Msg>> {
    Some(Task::done(Msg::Files(message)))
}

fn editor_msg(message: EditorMsg) -> Option<Task<Msg>> {
    send(FilesMsg::Editor(message))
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
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        text,
        ..
    } = event
    else {
        return app.files.editor_focus.then_some(Task::none());
    };
    let modifiers = *modifiers;
    let control = modifiers.control();
    let shift = modifiers.shift();
    let alt = modifiers.alt();
    let latin = match key.as_ref() {
        Key::Character(_) => key
            .to_latin(*physical_key)
            .map(|latin| latin.to_ascii_lowercase()),
        _ => None,
    };
    let chord = control && !alt;
    if chord && latin == Some('p') {
        return send(FilesMsg::FocusFileFilter);
    }
    if let Some(task) = super::row_menu::key(app, key, modifiers) {
        return Some(task);
    }
    if let Some(task) = super::review_keys::key(app, key, modifiers) {
        return Some(task);
    }
    if matches!(key, Key::Named(Named::Escape)) {
        let debug = &mut app.files.debug;
        if debug.line_menu.take().is_some()
            || debug.prompt.take().is_some()
            || std::mem::take(&mut debug.confirm_remove_all)
            || std::mem::take(&mut debug.running_open)
        {
            return Some(Task::none());
        }
        let ui = &mut app.files.editor_ui;
        if ui.menu.take().is_some() || ui.hunk.take().is_some() || ui.settings_open {
            ui.settings_open = false;
            return Some(Task::none());
        }
        if app.files.find_open {
            app.files.find_open = false;
            app.files.editor_focus = true;
            return Some(Task::none());
        }
    }
    if !app.files.editor_focus {
        return None;
    }
    if let Some(task) = super::assist::key(app, key, latin, modifiers) {
        return Some(task);
    }
    let symbol = match key {
        Key::Named(Named::F12) if control => Some(NavQuery::Implementation),
        Key::Named(Named::F12) if shift => Some(NavQuery::References),
        Key::Named(Named::F12) => Some(NavQuery::Definition),
        _ => None,
    };
    if let Some(query) = symbol {
        return Some(super::navigation::navigation_go(app, query));
    }
    if matches!(key, Key::Named(Named::F2)) {
        return send(FilesMsg::NavigationRenameStart);
    }
    if chord && latin == Some('k') {
        app.files.nav_ctrl_k = true;
        return Some(Task::none());
    }
    if app.files.nav_ctrl_k {
        app.files.nav_ctrl_k = false;
        if chord && latin == Some('i') {
            return send(FilesMsg::NavigationHover);
        }
    }
    // Command+H hides the app on a Mac, so replacing is Command+Option+F there, as in other Mac editors.
    let replace = is_mac_replace(latin, modifiers);
    if chord && matches!(latin, Some('f' | 'h')) || replace {
        app.files.find_open = true;
        app.files.editor_focus = false;
        app.files.editor_ui.replace_shown |= replace || latin == Some('h');
        if let Some(document) = active_document_for_reading(&mut app.files) {
            let selection = document.editor.selections().primary();
            let chosen = document
                .editor
                .buffer()
                .slice(selection.start(), selection.end());
            if !chosen.is_empty() && !chosen.contains('\n') {
                app.files.find_query = chosen;
            }
        }
        return Some(Task::batch([
            iced::widget::operation::focus(find_field()),
            iced::widget::operation::select_all(find_field()),
        ]));
    }
    match key {
        Key::Named(Named::F8) => return editor_msg(EditorMsg::NextProblem(!shift)),
        Key::Named(Named::F7) => return editor_msg(EditorMsg::NextChange(!shift)),
        Key::Named(Named::Enter) if alt && !control => {
            editor_actions::add_to_prompt(app);
            return Some(Task::none());
        }
        _ => {}
    }
    let typed = typed_text(text.as_deref(), modifiers);
    let page_rows = app
        .files
        .active_path()
        .and_then(|path| app.files.editors.get(path))
        .and_then(|document| document.view.page_rows());
    if typed.is_some() {
        app.files.last_editor_input = Some(std::time::Instant::now());
    }
    let before = super::assist::before(&app.files);
    let document = active_document_for_reading(&mut app.files)?;
    if document.read_only && edits(key, latin, typed, modifiers) {
        app.files.notice = Some("This file is read-only.".to_string());
        return Some(Task::none());
    }
    let surface = Surface {
        editor: &mut document.editor,
        view: &document.view,
        language: document.language,
        indent: &document.indent_rules,
    };
    let page = page_rows.unwrap_or(1);
    match edit_key(surface, key, latin, typed, modifiers, page) {
        // A chord on a letter leaves the lists as they are.
        KeyDone::Done if chord && latin.is_some() && typed.is_none() => Some(Task::none()),
        KeyDone::Done => {
            let typed = typed.filter(|_| !matches!(key, Key::Named(Named::Enter | Named::Tab)));
            Some(super::assist::after(app, before, typed))
        }
        KeyDone::Save => send(FilesMsg::SaveActive),
        KeyDone::Copy(cut) => Some(copy(app, cut)),
        KeyDone::Paste => Some(paste()),
        KeyDone::Pass => None,
    }
}

/// Puts in what an input method composed, as one undo step.
pub(super) fn composed(app: &mut App) -> Task<Msg> {
    let before = super::assist::before(&app.files);
    let Some(document) = active_document_for_reading(&mut app.files) else {
        return Task::none();
    };
    let Some(text) = document.view.take_composed() else {
        return Task::none();
    };
    if document.read_only {
        app.files.notice = Some("This file is read-only.".to_string());
        return Task::none();
    }
    let _ = document.editor.insert_composed(&text);
    app.files.last_editor_input = Some(std::time::Instant::now());
    super::assist::after(app, before, Some(&text))
}

/// The parts of one open text that the editing keys work on.
pub(in crate::app) struct Surface<'a> {
    pub editor: &'a mut Editor,
    pub view: &'a DocumentView,
    pub language: Language,
    pub indent: &'a IndentRules,
}

/// What is left for the caller to do after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum KeyDone {
    Done,
    Save,
    Copy(bool),
    Paste,
    /// Not an editing key.
    Pass,
}

/// The editing keys of the code editor: typing, undo, selection, folding, indenting and moving.
pub(in crate::app) fn edit_key(
    document: Surface<'_>,
    key: &Key,
    latin: Option<char>,
    typed: Option<&str>,
    modifiers: Modifiers,
    page: usize,
) -> KeyDone {
    let control = modifiers.control();
    let shift = modifiers.shift();
    let alt = modifiers.alt();
    let chord = control && !alt;
    // On a Mac Option goes by words and Command to the end of the line or the text.
    let edge = modifiers.macos_command();
    let word = if cfg!(target_os = "macos") {
        !edge && (alt || control)
    } else {
        control
    };
    let mut document = document;
    if let Some(typed) = typed.filter(|_| !matches!(key, Key::Named(Named::Enter | Named::Tab))) {
        let _ = document.editor.insert_text(typed);
        return KeyDone::Done;
    }
    if chord {
        if let Some(latin) = latin {
            match latin {
                's' if !shift => return KeyDone::Save,
                'a' if !shift => document.editor.select_all(),
                'z' if shift => {
                    let _ = document.editor.redo();
                }
                'z' => {
                    let _ = document.editor.undo();
                }
                'y' => {
                    let _ = document.editor.redo();
                }
                'd' if !shift => document.editor.add_selection_to_next_find_match(),
                'l' if shift => document.editor.select_all_occurrences(),
                '/' => {
                    let edit = dawsha_editor::lines::toggle_comment(
                        document.editor.buffer(),
                        document.editor.selections(),
                        document.language,
                    );
                    let _ = document.editor.apply(edit);
                }
                '[' | ']' | '{' | '}' if shift => {
                    let buffer = document.editor.buffer();
                    let line = buffer
                        .position_of(document.editor.selections().primary().head)
                        .line;
                    let folding = matches!(latin, '[' | '{');
                    document.view.set_fold(buffer, line, folding);
                    if folding {
                        leave_fold(&mut document, line);
                    }
                }
                'c' | 'x' if !shift => return KeyDone::Copy(latin == 'x'),
                'v' if !shift => return KeyDone::Paste,
                _ => return KeyDone::Pass,
            }
            return KeyDone::Done;
        }
    }
    match key {
        Key::Named(Named::Backspace) => {
            if edge {
                reach(document.editor, Motion::Home);
            } else if alt && word {
                reach(document.editor, Motion::WordLeft);
            }
            let _ = document.editor.delete_backward();
        }
        Key::Named(Named::Delete) => {
            if edge {
                reach(document.editor, Motion::End);
            } else if alt && word {
                reach(document.editor, Motion::WordRight);
            }
            let _ = document.editor.delete_forward();
        }
        Key::Named(Named::Enter) => {
            let _ = document.editor.insert_text("\n");
        }
        Key::Named(Named::Tab) => {
            let step = if shift {
                dawsha_editor::outdent
            } else {
                dawsha_editor::indent
            };
            let edit = step(
                document.editor.buffer(),
                document.editor.selections(),
                document.indent,
            );
            let _ = document.editor.apply(edit);
        }
        Key::Named(Named::ArrowLeft) => document.editor.move_cursors(
            if edge {
                Motion::Home
            } else if word {
                Motion::WordLeft
            } else {
                Motion::Left
            },
            shift,
        ),
        Key::Named(Named::ArrowRight) => document.editor.move_cursors(
            if edge {
                Motion::End
            } else if word {
                Motion::WordRight
            } else {
                Motion::Right
            },
            shift,
        ),
        Key::Named(Named::ArrowUp) if alt => apply_line_command(&mut document, shift, true),
        Key::Named(Named::ArrowDown) if alt => apply_line_command(&mut document, shift, false),
        Key::Named(Named::ArrowUp) if edge => {
            document.editor.move_cursors(Motion::DocumentStart, shift);
        }
        Key::Named(Named::ArrowDown) if edge => {
            document.editor.move_cursors(Motion::DocumentEnd, shift);
        }
        Key::Named(Named::ArrowUp) => vertical(&mut document, -1, shift),
        Key::Named(Named::ArrowDown) => vertical(&mut document, 1, shift),
        Key::Named(Named::Home) => document.editor.move_cursors(
            if control {
                Motion::DocumentStart
            } else {
                Motion::Home
            },
            shift,
        ),
        Key::Named(Named::End) => document.editor.move_cursors(
            if control {
                Motion::DocumentEnd
            } else {
                Motion::End
            },
            shift,
        ),
        Key::Named(Named::PageUp) => move_page(&mut document, Motion::Up, page, shift),
        Key::Named(Named::PageDown) => move_page(&mut document, Motion::Down, page, shift),
        _ => return KeyDone::Pass,
    }
    KeyDone::Done
}

/// Selects up to `motion` where nothing is selected, for a delete that takes more than a character.
fn reach(editor: &mut Editor, motion: Motion) {
    if editor.selections().items().iter().all(Selection::is_empty) {
        editor.move_cursors(motion, true);
    }
}

fn move_page(document: &mut Surface<'_>, motion: Motion, rows: usize, extend: bool) {
    for _ in 0..rows.max(1) {
        document.editor.move_cursors(motion, extend);
    }
}

/// Moves the carets a row when lines wrap, else a line, stepping over folded ones.
fn vertical(document: &mut Surface<'_>, delta: isize, extend: bool) {
    let buffer = document.editor.buffer();
    let held = document.editor.selections();
    let wrapped: Option<Vec<Selection>> = held
        .items()
        .iter()
        .map(|selection| {
            let head = document.view.row_move(buffer, selection.head, delta)?;
            Some(Selection {
                anchor: if extend { selection.anchor } else { head },
                head,
            })
        })
        .collect();
    if let Some(items) = wrapped {
        let primary = held.primary_index();
        document
            .editor
            .set_selections(Selections::from_list(items, primary));
        return;
    }
    let motion = if delta < 0 { Motion::Up } else { Motion::Down };
    loop {
        let before = document.editor.selections().primary().head;
        document.editor.move_cursors(motion, extend);
        let head = document.editor.selections().primary().head;
        let line = document.editor.buffer().position_of(head).line;
        if head == before || !document.view.hidden(line) {
            break;
        }
    }
}

/// Takes a caret out of the block that just folded over it.
fn leave_fold(document: &mut Surface<'_>, line: usize) {
    let buffer = document.editor.buffer();
    let tab = document.indent.tab_size;
    let header = dawsha_editor::structure::enclosing_fold(buffer, line, tab, |_| true);
    if let Some(end) = header.and_then(|header| buffer.line_end(header)) {
        document.editor.set_selections(Selections::at(end));
    }
}

fn edits(key: &Key, latin: Option<char>, typed: Option<&str>, modifiers: Modifiers) -> bool {
    if typed.is_some() {
        return true;
    }
    if modifiers.control() && !modifiers.alt() {
        return matches!(latin, Some('s' | 'z' | 'y' | 'x' | 'v' | '/'));
    }
    match key {
        Key::Named(Named::Backspace | Named::Delete | Named::Enter | Named::Tab) => true,
        Key::Named(Named::ArrowUp | Named::ArrowDown) => modifiers.alt() && modifiers.shift(),
        _ => false,
    }
}

/// Copies the selections, and takes them out for a cut.
pub(super) fn copy(app: &mut App, cut: bool) -> Task<Msg> {
    let Some(document) = active_document_for_reading(&mut app.files) else {
        return Task::none();
    };
    let content = document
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
        .join("\n");
    if cut {
        if document.read_only {
            app.files.notice = Some("This file is read-only.".to_string());
        } else {
            let _ = document.editor.delete_backward();
        }
    }
    if content.is_empty() {
        Task::none()
    } else {
        crate::app::clips::copied(app, content)
    }
}

pub(super) fn paste() -> Task<Msg> {
    iced::clipboard::read().map(|text| Msg::Files(FilesMsg::EditorPaste(text.unwrap_or_default())))
}

fn apply_line_command(document: &mut Surface<'_>, duplicate: bool, up: bool) {
    let command = if duplicate {
        dawsha_editor::lines::duplicate_lines
    } else {
        dawsha_editor::lines::move_lines
    };
    let edit = command(document.editor.buffer(), document.editor.selections(), !up);
    let _ = document.editor.apply(edit);
}
