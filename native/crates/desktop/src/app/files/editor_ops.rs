//! Editing, selection, find, save, and close actions for Files tabs.

use super::editor::{self, DiskNotice, EditorDocument};
use crate::app::{App, Msg};
use crate::files_load::{save_editor_with_encoding_and_bom, DiskStamp, SaveFailure, Saved};
use crate::files_ui::{CloseChoice, DiskDialog, FilesMsg, FilesState};
use iced::Task;

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// The matches of the find bar's query in the active document.
fn matches(
    state: &mut FilesState,
) -> Option<(&mut EditorDocument, crate::ui::code_editor::Matches)> {
    let query = state.find_query.clone();
    let options = state.editor_ui.find;
    let document = editor::active_document_for_reading(state)?;
    let found = document
        .view
        .matches(document.editor.buffer(), &query, options);
    Some((document, found))
}

fn choose(document: &mut EditorDocument, found: std::ops::Range<usize>) {
    document
        .editor
        .set_selections(dawsha_editor::Selections::single(
            dawsha_editor::Selection {
                anchor: found.start,
                head: found.end,
            },
        ));
    document.view.reveal();
}

/// Selects the first match at or after `from` the caret, wrapping.
fn find_from(state: &mut FilesState, from_start: bool) {
    let Some((document, found)) = matches(state) else {
        return;
    };
    let selection = document.editor.selections().primary();
    let from = if from_start {
        selection.start()
    } else {
        selection.end()
    };
    if let Some(next) = found
        .as_ref()
        .as_ref()
        .ok()
        .and_then(|found| dawsha_editor::next_match(found, from))
    {
        choose(document, next);
    }
}

pub(super) fn find_next(state: &mut FilesState) {
    find_from(state, false);
}

/// Follows the query as it is typed.
pub(super) fn find_typed(state: &mut FilesState) {
    find_from(state, true);
}

pub(super) fn find_previous(state: &mut FilesState) {
    let Some((document, found)) = matches(state) else {
        return;
    };
    let before = document.editor.selections().primary().start();
    let previous = found.as_ref().as_ref().ok().and_then(|found| {
        found
            .iter()
            .rev()
            .find(|range| range.start < before)
            .or(found.last())
            .cloned()
    });
    if let Some(previous) = previous {
        choose(document, previous);
    }
}

pub(super) fn replace_current(state: &mut FilesState) {
    let query = state.find_query.clone();
    let replacement = state.find_replacement.clone();
    let options = state.editor_ui.find;
    let Some(document) = editor::active_document_for_editing(state) else {
        return;
    };
    let selected = document.editor.selections().primary();
    let change =
        dawsha_editor::replace_all(document.editor.buffer(), &query, &replacement, options)
            .ok()
            .and_then(|changes| {
                changes
                    .into_iter()
                    .find(|change| change.start == selected.start() && change.end == selected.end())
            });
    if let Some(change) = change {
        let caret = change.start + change.text.chars().count();
        let edit = dawsha_editor::Edit::with_selections(
            vec![change],
            dawsha_editor::Selections::at(caret),
        );
        let _ = document.editor.apply(edit);
    }
    find_next(state);
}

pub(super) fn replace_all(state: &mut FilesState) {
    let query = state.find_query.clone();
    let replacement = state.find_replacement.clone();
    let options = state.editor_ui.find;
    let Some(document) = editor::active_document_for_editing(state) else {
        return;
    };
    let Ok(changes) =
        dawsha_editor::replace_all(document.editor.buffer(), &query, &replacement, options)
    else {
        return;
    };
    let edit = dawsha_editor::Edit::following(document.editor.selections(), changes);
    let _ = document.editor.apply(edit);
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
    crate::work::perform(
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
            super::editor_actions::refresh(app, path.clone()),
            super::local_history::queue_saved_record(app, folder.clone(), path.clone(), text),
            Task::done(wrap(FilesMsg::DebugFileSaved(folder, path))),
        ])
    })
}
