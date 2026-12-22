//! Loads, compares, and restores saved versions in the Files History panel.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, LocalHistoryState};
use iced::Task;

const CURRENT_VERSION: &str = "now";
const MAX_DIFF_ROWS: usize = 400;

/// Handles History panel messages and starts isolated store operations.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::HistoryRefresh => return Some(refresh(app)),
        FilesMsg::HistoryListed(result) => {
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
            app.files.history.comparison.clear();
        }
        FilesMsg::HistorySelect(id) => return Some(read(app, id)),
        FilesMsg::HistoryRead(id, result) => {
            app.files.history.selected = Some(id);
            app.files.history.error = result.as_ref().err().cloned();
            app.files.history.text = result.ok();
            app.files.history.comparison.clear();
        }
        FilesMsg::HistoryCompare => compare(app),
        FilesMsg::HistoryCompareWith(id) => return Some(read_comparison(app, id)),
        FilesMsg::HistoryCompared(id, result) => {
            if let Ok(target) = result {
                compare_text(app, &target);
                app.files.history.comparison_target = Some(id);
            } else {
                app.files.history.comparison.clear();
                app.files.history.error = Some("That version is no longer kept.".to_string());
            }
        }
        FilesMsg::HistoryAskRestore(id) => app.files.history.confirm_restore = Some(id),
        FilesMsg::HistoryConfirmRestore(confirmed) => {
            let Some(id) = app.files.history.confirm_restore.take() else {
                return Some(Task::none());
            };
            if confirmed {
                return Some(restore(app, id));
            }
        }
        _ => return None,
    }
    Some(Task::none())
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
    let store = app.local_history.clone();
    Task::perform(
        async move { Ok(dawsha_files::history_versions(&store, &folder, &path, true)) },
        |result| Msg::Files(FilesMsg::HistoryListed(result)),
    )
}

fn read(app: &App, id: String) -> Task<Msg> {
    if id == CURRENT_VERSION {
        let text = app
            .files
            .active_path()
            .and_then(|path| app.files.editors.get(path))
            .map(|document| document.editor.text())
            .unwrap_or_default();
        return Task::done(Msg::Files(FilesMsg::HistoryRead(id, Ok(text))));
    }
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        return Task::none();
    };
    let store = app.local_history.clone();
    let read_id = id.clone();
    Task::perform(
        async move { dawsha_files::history_read(&store, &folder, &path, &read_id) },
        move |result| Msg::Files(FilesMsg::HistoryRead(id, result)),
    )
}

fn read_comparison(app: &App, id: String) -> Task<Msg> {
    if id == CURRENT_VERSION {
        let text = app
            .files
            .active_path()
            .and_then(|path| app.files.editors.get(path))
            .map(|document| document.editor.text())
            .unwrap_or_default();
        return Task::done(Msg::Files(FilesMsg::HistoryCompared(id, Ok(text))));
    }
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        return Task::none();
    };
    let store = app.local_history.clone();
    let read_id = id.clone();
    Task::perform(
        async move { dawsha_files::history_read(&store, &folder, &path, &read_id) },
        move |result| Msg::Files(FilesMsg::HistoryCompared(id, result)),
    )
}

fn compare(app: &mut App) {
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

fn restore(app: &mut App, id: String) -> Task<Msg> {
    let (Some(folder), Some(path)) = (
        app.files.folder.clone(),
        app.files.active_path().map(str::to_string),
    ) else {
        return Task::none();
    };
    let Some(text) = app.files.history.text.clone() else {
        return Task::none();
    };
    if id == CURRENT_VERSION {
        return Task::none();
    }
    if let Some(document) = app.files.editors.get(&path) {
        let _ = dawsha_files::history_snapshot(
            &app.local_history,
            &folder,
            &path,
            &document.editor.text(),
            dawsha_files::HistorySource::Buffer,
        );
        let _ = app.local_history.flush();
    }
    if let Some(document) = app.files.editors.get_mut(&path) {
        document.editor.select_all();
        let _ = document.editor.insert_text(&text);
    }
    app.files.history.selected = Some(id);
    super::editor_ops::save_path(app, &path, None)
}
