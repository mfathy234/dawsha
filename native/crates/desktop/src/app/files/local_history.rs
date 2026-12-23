//! Loads, compares, and restores saved versions in the Files History panel.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, HistoryRequest, LocalHistoryState};
use iced::Task;

const CURRENT_VERSION: &str = "now";
const MAX_DIFF_ROWS: usize = 400;

/// Handles History panel messages and starts isolated store operations.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::HistoryRefresh => return Some(refresh(app)),
        FilesMsg::HistoryListed(request, result) => {
            if app.files.history.list_request.as_ref() != Some(&request)
                || !is_current_file(app, &request)
            {
                return Some(Task::none());
            }
            app.files.history.list_request = None;
            app.files.history.commits_error = None;
            app.files.history.error = result.as_ref().err().cloned();
            app.files.history.versions = result.unwrap_or_default();
            if let Some(id) = app.files.history.selected.clone() {
                if app
                    .files
                    .history
                    .versions
                    .iter()
                    .any(|version| version.id == id)
                {
                    return Some(read(app, id));
                }
            }
            app.files.history.selected = None;
            app.files.history.text = None;
            app.files.history.text_request = None;
            app.files.history.comparison.clear();
        }
        FilesMsg::HistoryCommitsFailed(request, versions, error) => {
            if app.files.history.list_request.as_ref() != Some(&request)
                || !is_current_file(app, &request)
            {
                return Some(Task::none());
            }
            app.files.history.list_request = None;
            app.files.history.error = None;
            app.files.history.commits_error = Some(error);
            app.files.history.versions = versions;
        }
        FilesMsg::HistorySelect(id) => return Some(read(app, id)),
        FilesMsg::HistoryRead(request, result) => {
            if app.files.history.read_request.as_ref() != Some(&request)
                || !is_current_file(app, &request)
            {
                return Some(Task::none());
            }
            app.files.history.read_request = None;
            app.files.history.selected = Some(request.id.clone());
            app.files.history.error = result.as_ref().err().cloned();
            app.files.history.text = result.ok();
            app.files.history.text_request = Some(request);
            app.files.history.comparison.clear();
        }
        FilesMsg::HistoryCompare => compare(app),
        FilesMsg::HistoryCompareWith(id) => return Some(read_comparison(app, id)),
        FilesMsg::HistoryCompared(request, result) => {
            if app.files.history.compare_request.as_ref() != Some(&request)
                || !is_current_file(app, &request)
                || app
                    .files
                    .history
                    .text_request
                    .as_ref()
                    .is_none_or(|origin| {
                        origin.folder != request.folder || origin.path != request.path
                    })
            {
                return Some(Task::none());
            }
            app.files.history.compare_request = None;
            if let Ok(target) = result {
                compare_text(app, &target);
                app.files.history.comparison_target = Some(request.id);
            } else {
                app.files.history.comparison.clear();
                app.files.history.error = Some("That version is no longer kept.".to_string());
            }
        }
        FilesMsg::HistoryAskRestore(id) => {
            if let Some(request) = app
                .files
                .history
                .text_request
                .clone()
                .filter(|request| request.id == id && is_current_file(app, request))
            {
                app.files.history.confirm_restore = Some(id);
                app.files.history.restore_request = Some(request);
            }
        }
        FilesMsg::HistoryConfirmRestore(confirmed) => {
            let Some(id) = app.files.history.confirm_restore.take() else {
                return Some(Task::none());
            };
            let request = app.files.history.restore_request.take();
            if confirmed {
                let Some(restore_request) = request.filter(|request| {
                    request.id == id
                        && app.files.history.text_request.as_ref() == Some(request)
                        && is_current_file(app, request)
                }) else {
                    return Some(Task::none());
                };
                if app.files.history.text.is_none() {
                    return Some(read(app, id));
                }
                return Some(restore(app, id, restore_request));
            }
        }
        FilesMsg::HistoryRestoreSnapshot(request, text, original, result) => {
            if !is_current_file(app, &request)
                || app.files.history.text_request.as_ref() != Some(&request)
            {
                return Some(Task::none());
            }
            if let Err(error) = result {
                app.files.notice = Some(format!(
                    "Could not keep the current text before restore: {error}"
                ));
                return Some(Task::none());
            }
            let Some(document) = app.files.editors.get_mut(&request.path) else {
                return Some(Task::none());
            };
            if document.read_only {
                app.files.notice = Some("This large file is read-only.".to_string());
                return Some(Task::none());
            }
            if document.editor.text() != original {
                app.files.notice = Some(
                    "The editor changed while the version was being prepared. Restore was stopped."
                        .to_string(),
                );
                return Some(Task::none());
            }
            let expected = document.disk;
            document.editor.select_all();
            if document.editor.insert_text(&text).is_err() {
                app.files.notice = Some(
                    "Could not replace the editor text with this history version.".to_string(),
                );
                return Some(Task::none());
            }
            app.files.history.selected = Some(request.id);
            return Some(super::editor_ops::save_path(
                app,
                &request.path,
                Some(expected),
            ));
        }
        _ => return None,
    }
    Some(Task::none())
}

pub(super) fn queue_saved_record(
    app: &mut App,
    folder: String,
    path: String,
    text: String,
) -> Task<Msg> {
    app.local_history_queue.push_back((folder, path, text));
    flush_next(app)
}

pub(super) fn flush_next(app: &mut App) -> Task<Msg> {
    if app.local_history_running {
        return Task::none();
    }
    let Some(record) = app.local_history_queue.pop_front() else {
        return Task::none();
    };
    app.local_history_running = true;
    app.local_history_current = Some(record.clone());
    let store = app.local_history.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                store.record(
                    &record.0,
                    &record.1,
                    &record.2,
                    dawsha_files::RecordOptions {
                        source: dawsha_files::HistorySource::You,
                        by: None,
                        label: Some("Saved".to_string()),
                        at: None,
                    },
                );
                store.flush()
            })
            .join()
            .map_err(|_| "Local History could not finish saving.".to_string())?
        },
        Msg::LocalHistoryFlushed,
    )
}

/// Lists saved versions of the active editor file.
pub(super) fn refresh(app: &mut App) -> Task<Msg> {
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        app.files.history = LocalHistoryState::default();
        return Task::none();
    };
    let request = next_request(
        &mut app.files.history,
        folder.clone(),
        path.clone(),
        String::new(),
    );
    app.files.history.list_request = Some(request.clone());
    app.files.history.requested = Some((folder.clone(), path.clone()));
    let store = app.local_history.clone();
    crate::work::perform(
        async move {
            let saved = dawsha_files::history_versions(&store, &folder, &path, false);
            (saved, super::history::commit_versions(&folder, &path))
        },
        move |(mut versions, commits)| {
            Msg::Files(match commits {
                Ok(commits) => {
                    versions.extend(commits);
                    versions.sort_by_key(|version| std::cmp::Reverse(version.at));
                    FilesMsg::HistoryListed(request, Ok(versions))
                }
                Err(error) => FilesMsg::HistoryCommitsFailed(request, versions, error),
            })
        },
    )
}

/// Lists again when the shown history belongs to another file than the one now open.
pub(super) fn follow_active_file(app: &mut App) -> Option<Task<Msg>> {
    let shown = app.files.mode == crate::files_ui::FilesMode::History
        || (!app.files.inspector_hidden
            && app.files.inspector_tab == crate::files_ui::FilesInspectorTab::Activity);
    if !shown {
        return None;
    }
    let folder = app.files.folder.as_deref()?;
    let path = app.files.active_path()?;
    let listed = app
        .files
        .history
        .requested
        .as_ref()
        .is_some_and(|(of_folder, of_path)| of_folder == folder && of_path == path);
    (!listed).then(|| refresh(app))
}

fn read(app: &mut App, id: String) -> Task<Msg> {
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        return Task::none();
    };
    let request = next_request(
        &mut app.files.history,
        folder.clone(),
        path.clone(),
        id.clone(),
    );
    app.files.history.read_request = Some(request.clone());
    if id == CURRENT_VERSION {
        let text = app
            .files
            .active_path()
            .and_then(|path| app.files.editors.get(path))
            .map(|document| document.editor.text())
            .unwrap_or_default();
        return Task::done(Msg::Files(FilesMsg::HistoryRead(request, Ok(text))));
    }
    let read_id = id.clone();
    let store = app.local_history.clone();
    crate::work::perform(
        async move { dawsha_files::history_read(&store, &folder, &path, &read_id) },
        move |result| Msg::Files(FilesMsg::HistoryRead(request, result)),
    )
}

fn read_comparison(app: &mut App, id: String) -> Task<Msg> {
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        return Task::none();
    };
    let request = next_request(
        &mut app.files.history,
        folder.clone(),
        path.clone(),
        id.clone(),
    );
    app.files.history.compare_request = Some(request.clone());
    if id == CURRENT_VERSION {
        let text = app
            .files
            .active_path()
            .and_then(|path| app.files.editors.get(path))
            .map(|document| document.editor.text())
            .unwrap_or_default();
        return Task::done(Msg::Files(FilesMsg::HistoryCompared(request, Ok(text))));
    }
    let read_id = id.clone();
    let store = app.local_history.clone();
    crate::work::perform(
        async move { dawsha_files::history_read(&store, &folder, &path, &read_id) },
        move |result| Msg::Files(FilesMsg::HistoryCompared(request, result)),
    )
}

fn compare(app: &mut App) {
    if app
        .files
        .history
        .text_request
        .as_ref()
        .is_none_or(|request| !is_current_file(app, request))
    {
        return;
    }
    let Some(old) = app.files.history.text.clone() else {
        return;
    };
    let Some(path) = app.files.active_path() else {
        return;
    };
    let Some(document) = app.files.editors.get(path) else {
        return;
    };
    let current = document.editor.text();
    app.files.history.comparison = comparison_lines(&old, &current);
    app.files.history.comparison_target = Some(CURRENT_VERSION.to_string());
}

fn compare_text(app: &mut App, target: &str) {
    let Some(old) = app.files.history.text.clone() else {
        return;
    };
    app.files.history.comparison = comparison_lines(&old, target);
}

fn comparison_lines(old: &str, target: &str) -> Vec<(bool, String)> {
    let before = dawsha_files::split_lines(old);
    let after = dawsha_files::split_lines(target);
    dawsha_files::diff_hunks(&before, &after)
        .into_iter()
        .flat_map(|hunk| {
            before[hunk.start..hunk.end]
                .iter()
                .cloned()
                .map(|line| (false, line))
                .chain(hunk.lines.into_iter().map(|line| (true, line)))
        })
        .take(MAX_DIFF_ROWS)
        .collect()
}

fn restore(app: &mut App, id: String, request: HistoryRequest) -> Task<Msg> {
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        return Task::none();
    };
    let Some(text) = app.files.history.text.clone() else {
        return read(app, id);
    };
    let Some(origin) = app.files.history.text_request.as_ref() else {
        return read(app, id);
    };
    if origin.id != id || !is_current_file(app, origin) {
        return read(app, id);
    }
    if id == CURRENT_VERSION {
        return Task::none();
    }
    let Some(document) = app.files.editors.get(&path) else {
        return Task::none();
    };
    let current = document.editor.text();
    let snapshot_text = current.clone();
    let store = app.local_history.clone();
    crate::work::perform(
        async move {
            dawsha_files::history_snapshot(
                &store,
                &folder,
                &path,
                &snapshot_text,
                dawsha_files::HistorySource::Buffer,
            )?;
            store.flush()
        },
        move |result| {
            Msg::Files(FilesMsg::HistoryRestoreSnapshot(
                request, text, current, result,
            ))
        },
    )
}

fn next_request(
    state: &mut LocalHistoryState,
    folder: String,
    path: String,
    id: String,
) -> HistoryRequest {
    state.request_number = state.request_number.saturating_add(1);
    HistoryRequest {
        folder,
        path,
        id,
        number: state.request_number,
    }
}

fn is_current_file(app: &App, request: &HistoryRequest) -> bool {
    app.files.folder.as_deref() == Some(request.folder.as_str())
        && app.files.active_path() == Some(request.path.as_str())
}
