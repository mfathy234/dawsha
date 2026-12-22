//! Editing, selection, find, save, and close actions for Files tabs.

use super::editor::{self, DiskNotice};
use crate::app::{App, Msg};
use crate::files_load::{save_editor_with_encoding_and_bom, DiskStamp, SaveFailure, Saved};
use crate::files_ui::{CloseChoice, DiskDialog, FilesMsg, FilesState};
use iced::Task;

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

pub(super) fn find_next(state: &mut FilesState) {
    let query = state.find_query.clone();
    let Some(document) = editor::active_document_for_reading(state) else {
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
    let Some(document) = editor::active_document_for_editing(state) else {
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
    let Some(document) = editor::active_document_for_editing(state) else {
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

/// A pointer position in the editor's content, when it is scrolled sideways.
pub(super) fn scrolled(point: iced::Point, x: f32) -> iced::Point {
    iced::Point::new(point.x + x, point.y)
}

pub(super) fn pointer_pressed(app: &mut App) -> bool {
    app.files.editor_focus = true;
    let point = scrolled(app.files.editor_pointer, app.files.editor_scroll_x);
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
    let Some(document) = editor::active_document_for_reading(&mut app.files) else {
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
    let point = scrolled(point, app.files.editor_scroll_x);
    let Some(document) = editor::active_document_for_reading(&mut app.files) else {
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
    let path = tab.path.clone();
    if app
        .files
        .editors
        .get(&path)
        .is_some_and(|document| document.is_dirty())
    {
        app.files.close_confirmation = Some(path);
        return;
    }
    close_path(app, &path);
}

fn close_path(app: &mut App, path: &str) {
    let active_before = app.files.active_path().map(str::to_string);
    let Some(index) = app.files.tabs.iter().position(|tab| tab.path == path) else {
        return;
    };
    app.files.close_tab(index);
    app.files.editors.remove(path);
    app.files.encoding_requests.remove(path);
    app.files.nav_history.forget(path);
    if app.files.active_path() != active_before.as_deref() {
        super::editor_tabs::clear_history(&mut app.files);
    }
}

pub(super) fn close_choice(app: &mut App, choice: CloseChoice) -> Task<Msg> {
    let Some(path) = app.files.close_confirmation.take() else {
        return Task::none();
    };
    match choice {
        CloseChoice::Cancel => Task::none(),
        CloseChoice::Discard => {
            close_path(app, &path);
            Task::none()
        }
        CloseChoice::Save => {
            app.files.close_after_save = Some(path.clone());
            let expected = app.files.editors.get(&path).map(|document| document.disk);
            save_path(app, &path, expected)
        }
    }
}

pub(super) fn save_active(app: &mut App) -> Task<Msg> {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return Task::none();
    };
    match app.files.editors.get(&path) {
        Some(document) if document.is_dirty() => {
            let expected = Some(document.disk);
            save_path(app, &path, expected)
        }
        _ => Task::none(),
    }
}

/// Starts writing the document over `expected`, unless a save of it is already running.
pub(super) fn save_path(app: &mut App, path: &str, expected: Option<DiskStamp>) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get_mut(path) else {
        return Task::none();
    };
    if document.read_only {
        app.files.notice = Some("This large file is read-only.".to_string());
        return Task::none();
    }
    if document.saving {
        return Task::none();
    }
    document.saving = true;
    let path = path.to_string();
    let result_path = path.clone();
    let result_folder = folder.clone();
    let bytes = document.editor.to_bytes();
    let sent = bytes.clone();
    let original = document.saved_text.clone();
    let encoding = document.encoding.clone();
    let bom = document.bom;
    Task::perform(
        async move {
            save_editor_with_encoding_and_bom(
                &folder,
                &path,
                &bytes,
                &original,
                expected,
                Some(&encoding),
                bom,
            )
        },
        move |result| {
            wrap(FilesMsg::EditorSaved(
                result_folder,
                result_path.clone(),
                sent.clone(),
                result,
            ))
        },
    )
}

pub(super) fn saved(
    app: &mut App,
    folder: &str,
    path: &str,
    sent: &[u8],
    result: Result<Saved, SaveFailure>,
) -> Task<Msg> {
    if !app.files.shows_folder(Some(folder)) {
        return Task::none();
    }
    let Some(document) = app
        .files
        .editors
        .get_mut(path)
        .filter(|document| document.saving)
    else {
        return Task::none();
    };
    document.saving = false;
    let closing = app.files.close_after_save.as_deref() == Some(path);
    let mut history_record = None;
    if closing {
        app.files.close_after_save = None;
    }
    match result {
        Ok(saved) => {
            if let Some(folder) = app.files.folder.as_deref() {
                history_record = Some((folder.to_string(), path.to_string(), saved.text.clone()));
            }
            document.saved_text = saved.text;
            document.disk = saved.stamp;
            document.notice = None;
            if document.editor.to_bytes() != sent {
                document.editor.mark_unsaved();
            } else {
                document.editor.mark_saved();
                if closing {
                    close_path(app, path);
                }
            }
        }
        Err(SaveFailure::Changed(seen)) => {
            document.notice = Some(match seen {
                Some(_) => DiskNotice::Changed,
                None => DiskNotice::Deleted,
            });
            app.files.disk_dialog = Some(DiskDialog {
                path: path.to_string(),
                seen,
            });
        }
        Err(SaveFailure::Failed(error)) => app.files.notice = Some(error),
    }
    history_record.map_or_else(Task::none, |(folder, path, text)| {
        Task::batch([
            super::local_history::queue_saved_record(app, folder.clone(), path.clone(), text),
            Task::done(wrap(FilesMsg::DebugFileSaved(folder, path))),
        ])
    })
}
