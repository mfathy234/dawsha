//! Editing, selection, find, save, and close actions for Files tabs.

use super::editor;
use crate::app::{App, Msg};
use crate::files_load::save_editor;
use crate::files_ui::{CloseChoice, FilesMsg, FilesState};
use iced::Task;

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

pub(super) fn find_next(state: &mut FilesState) {
    let query = state.find_query.clone();
    let Some(document) = editor::active_document_mut(state) else {
        return;
    };
    let options = dawsha_editor::FindOptions::default();
    let Ok(matches) = dawsha_editor::find::find_all(document.editor.buffer(), &query, options)
    else {
        return;
    };
    let Some(found) =
        dawsha_editor::find::next_match(&matches, document.editor.selections().primary().head)
    else {
        return;
    };
    document
        .editor
        .set_selections(dawsha_editor::Selections::single(
            dawsha_editor::Selection {
                anchor: found.start,
                head: found.end,
            },
        ));
}

pub(super) fn replace_current(state: &mut FilesState) {
    let query = state.find_query.clone();
    let replacement = state.find_replacement.clone();
    let Some(document) = editor::active_document_mut(state) else {
        return;
    };
    let selected = document.editor.selections().primary();
    if selected.is_empty()
        || document
            .editor
            .buffer()
            .slice(selected.start(), selected.end())
            != query
    {
        let _ = document;
        find_next(state);
        return;
    }
    let caret = selected.start() + replacement.chars().count();
    let change = dawsha_editor::Change {
        start: selected.start(),
        end: selected.end(),
        text: replacement,
    };
    let edit =
        dawsha_editor::Edit::with_selections(vec![change], dawsha_editor::Selections::at(caret));
    let _ = document.editor.apply(edit);
    find_next(state);
}

pub(super) fn replace_all(state: &mut FilesState) {
    let query = state.find_query.clone();
    let replacement = state.find_replacement.clone();
    let Some(document) = editor::active_document_mut(state) else {
        return;
    };
    let Ok(changes) = dawsha_editor::find::replace_all(
        document.editor.buffer(),
        &query,
        &replacement,
        dawsha_editor::FindOptions::default(),
    ) else {
        return;
    };
    let edit = dawsha_editor::Edit::following(document.editor.selections(), changes);
    let _ = document.editor.apply(edit);
}

pub(super) fn pointer_pressed(app: &mut App) -> bool {
    app.files.editor_focus = true;
    let point = app.files.editor_pointer;
    let font_size = app.settings.font_size;
    let modifiers = app.files.editor_modifiers;
    let scroll_offset = app.files.editor_scroll_offset;
    let Some(offset) = app
        .files
        .active
        .and_then(|index| app.files.tabs.get(index))
        .and_then(|tab| app.files.editors.get(&tab.path))
        .map(|document| {
            editor::map_pointer_offset(document.editor.buffer(), point, font_size, scroll_offset)
        })
    else {
        return false;
    };
    let now = std::time::Instant::now();
    let count = app
        .files
        .editor_last_click
        .filter(|(last_offset, at, _)| {
            *last_offset == offset
                && now.duration_since(*at) <= std::time::Duration::from_millis(500)
        })
        .map_or(1, |(_, _, count)| count.saturating_add(1).min(3));
    app.files.editor_last_click = Some((offset, now, count));
    let click = match count {
        1 => editor::PointerClick::Single,
        2 => editor::PointerClick::Double,
        _ => editor::PointerClick::Triple,
    };
    let Some(document) = editor::active_document_mut(&mut app.files) else {
        return false;
    };
    if modifiers.control() && !modifiers.alt() && !modifiers.shift() {
        document
            .editor
            .set_selections(dawsha_editor::Selections::at(offset));
        app.files.editor_drag_anchor = None;
        return true;
    }
    let anchor = document.editor.selections().primary().anchor;
    document.pointer_click(offset, click, modifiers.alt(), modifiers.shift());
    app.files.editor_drag_anchor = if modifiers.alt() {
        None
    } else if modifiers.shift() {
        Some(anchor)
    } else {
        Some(document.editor.selections().primary().anchor)
    };
    false
}

pub(super) fn pointer_moved(app: &mut App, point: iced::Point) {
    app.files.editor_pointer = point;
    let Some(anchor) = app.files.editor_drag_anchor else {
        return;
    };
    let font_size = app.settings.font_size;
    let scroll_offset = app.files.editor_scroll_offset;
    let Some(document) = editor::active_document_mut(&mut app.files) else {
        return;
    };
    let head =
        editor::map_pointer_offset(document.editor.buffer(), point, font_size, scroll_offset);
    document
        .editor
        .set_selections(dawsha_editor::Selections::single(
            dawsha_editor::Selection { anchor, head },
        ));
}

pub(super) fn close_tab(app: &mut App, index: usize) {
    let Some(tab) = app.files.tabs.get(index) else {
        return;
    };
    if app
        .files
        .editors
        .get(&tab.path)
        .is_some_and(|document| document.is_dirty())
    {
        app.files.close_confirmation = Some(index);
        return;
    }
    let path = tab.path.clone();
    app.files.close_tab(index);
    app.files.editors.remove(&path);
    app.files.nav_history.forget(&path);
}

pub(super) fn close_choice(app: &mut App, choice: CloseChoice) -> Task<Msg> {
    let Some(index) = app.files.close_confirmation else {
        return Task::none();
    };
    app.files.close_confirmation = None;
    match choice {
        CloseChoice::Cancel => Task::none(),
        CloseChoice::Discard => {
            if let Some(tab) = app.files.tabs.get(index) {
                let path = tab.path.clone();
                app.files.close_tab(index);
                app.files.editors.remove(&path);
                app.files.nav_history.forget(&path);
            }
            Task::none()
        }
        CloseChoice::Save => {
            app.files.close_after_save = Some(index);
            save_index(app, index)
        }
    }
}

pub(super) fn save_active(app: &mut App) -> Task<Msg> {
    match app.files.active {
        Some(index) => save_index(app, index),
        None => Task::none(),
    }
}

fn save_index(app: &mut App, index: usize) -> Task<Msg> {
    let (Some(folder), Some(tab)) = (app.files.folder.clone(), app.files.tabs.get(index)) else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&tab.path) else {
        return Task::none();
    };
    let path = tab.path.clone();
    let result_path = path.clone();
    let bytes = document.editor.to_bytes();
    let original = document.saved_text.clone();
    Task::perform(
        async move { save_editor(&folder, &path, &bytes, &original) },
        move |result| wrap(FilesMsg::EditorSaved(result_path.clone(), result)),
    )
}

pub(super) fn saved(app: &mut App, path: &str, result: Result<String, String>) -> Task<Msg> {
    match result {
        Ok(text) => {
            if let Some(document) = app.files.editors.get_mut(path) {
                document.saved_text = text;
                document.editor.mark_saved();
            }
            if let Some(index) = app.files.close_after_save.take() {
                if let Some(tab) = app.files.tabs.get(index) {
                    let closing = tab.path.clone();
                    app.files.close_tab(index);
                    app.files.editors.remove(&closing);
                    app.files.nav_history.forget(&closing);
                }
            }
        }
        Err(error) => {
            app.files.close_after_save = None;
            app.files.notice = Some(error);
        }
    }
    Task::none()
}
