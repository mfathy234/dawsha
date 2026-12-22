//! The Files layout's glue: project watching and message dispatch for the explorer, editor, navigation, tests, and profiler.

mod debug;
pub(crate) mod debug_run;
pub(crate) mod debug_runtime;
mod disk;
pub mod editor;
mod editor_ops;
mod editor_tabs;
mod explorer;
mod file_history;
pub mod git_extras;
pub mod history;
pub mod nav;
pub mod nav_history;
pub mod nav_rename;
mod navigation;
mod ops;
mod profiler;
mod rename_ops;
pub mod scm;
mod search;
mod stale;
mod testing_profiler;
pub mod trash_project;

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use dawsha_files::{list_project, watch_project, ErrorFn, DEBOUNCE, MAX_PENDING};
use iced::Task;

use super::{App, Layout, Msg};
use crate::files_ui::{FilesMsg, FilesState};

/// Reads the recent Git commits for a project-relative file path.
pub fn read_file_history(
    folder: &str,
    path: &str,
) -> Result<Vec<crate::files_ui::FileCommit>, String> {
    file_history::read(folder, path)
}

/// The watch tells the user when it cannot see the project's changes.
const WATCH_FAILED: &str = "The project's changes are not seen live. Use Refresh to read them.";

pub(super) fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn current_folder(app: &App) -> Option<String> {
    app.panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
        .filter(|cwd| !cwd.is_empty())
        .or_else(|| app.settings.folder.clone())
}

/// Runs on the window's tick while the Files layout shows: follows the folder, starts its watch, lists it when it
/// has not been listed, and reads it again when the watcher saw a change.
pub(super) fn files_tick(app: &mut App) -> Task<Msg> {
    let folder = current_folder(app);
    let task = files_tick_inner(app);
    match folder {
        Some(folder) => tag_folder_task(task, folder),
        None => task,
    }
}

fn files_tick_inner(app: &mut App) -> Task<Msg> {
    if app.layout != Layout::Files {
        if app.files.profiler.counters_running {
            app.files.profiler.counters_running = false;
            app.files.profiler.counter_due = None;
            if let Some(service) = &app.files.profiler.service {
                service.counters_stop();
            }
        }
        return Task::none();
    }
    if app
        .files
        .last_editor_input
        .is_some_and(|at| at.elapsed() >= std::time::Duration::from_millis(500))
    {
        if let Some(document) = editor::active_document_mut(&mut app.files) {
            document.editor.break_undo_group();
        }
        app.files.last_editor_input = None;
    }
    if let Some((path, offset, due)) = app.files.nav_hover_due.as_ref() {
        if due.elapsed() >= std::time::Duration::from_millis(500) {
            let path = path.clone();
            let offset = *offset;
            app.files.nav_hover_due = None;
            return Task::done(wrap(FilesMsg::NavigationHoverAt(path, offset)));
        }
    }
    let folder = current_folder(app);
    if app.files.folder != folder {
        if let Some(previous) = app.files.folder.clone() {
            for path in app.files.navigation_text.keys() {
                nav::close(&previous, path);
            }
        }
        app.files.navigation_text.clear();
        app.files.diagnostics.clear();
        app.files.language_status = None;
        app.files.language_can_install = false;
        app.files.language_install = None;
        app.files.workspace_typescript = None;
        app.files.workspace_typescript_checked = None;
        app.files.workspace_typescript_read_pending = None;
        app.files.workspace_typescript_prompt = None;
        app.files.workspace_typescript_action = None;
        app.files.language_restart = None;
        app.files.nav_request_id = None;
        app.files.nav_request_text = None;
        app.files.stale_callers_request = None;
        app.files.stale_callers = None;
    }
    app.files.set_folder(folder.clone());
    if let (Some(folder), Some(path)) = (folder.as_ref(), app.files.active_path()) {
        if dawsha_lsp::types::Language::for_path(path)
            == Some(dawsha_lsp::types::Language::TypeScript)
            && app.files.workspace_typescript_checked.as_deref() != Some(folder)
            && app.files.workspace_typescript_read_pending.as_deref() != Some(folder)
        {
            return Task::done(wrap(FilesMsg::NavigationWorkspaceTypescriptRead(
                folder.clone(),
            )));
        }
    }
    if let Some((session, started_at, baseline)) = app
        .panes
        .get(app.focused)
        .filter(|pane| {
            folder.as_deref().is_some_and(|folder| {
                pane.launch
                    .as_ref()
                    .is_some_and(|launch| launch.cwd == folder)
            })
        })
        .and_then(|pane| {
            pane.baseline.clone().and_then(|baseline| {
                pane.launch
                    .as_ref()
                    .map(|launch| (pane.snapshot.session, launch.started_at, baseline))
            })
        })
        .filter(|(session, started_at, _)| {
            app.files.scm.baseline_session != Some((*session, *started_at))
        })
    {
        return scm::show_session_baseline(app, session, started_at, baseline);
    }
    let focused_baseline = app
        .panes
        .get(app.focused)
        .filter(|pane| {
            folder.as_deref().is_some_and(|folder| {
                pane.launch
                    .as_ref()
                    .is_some_and(|launch| launch.cwd == folder)
            })
        })
        .and_then(|pane| {
            pane.launch
                .as_ref()
                .map(|launch| (pane.snapshot.session, launch.started_at))
        });
    if app.files.scm.baseline_session != focused_baseline {
        app.files.scm.baseline = None;
        app.files.scm.baseline_session = None;
        app.files.scm.since_status = None;
        app.files.scm.since_diff = None;
        app.files.scm.since_selected = None;
        app.files.scm.baseline_busy = false;
    }
    sync_navigation(&mut app.files);
    for event in nav::take_events() {
        match event {
            nav::Event::Diagnostics(event)
                if app.files.folder.as_deref() == Some(&event.folder) =>
            {
                let path = event.path.replace('\\', "/");
                if app.files.tabs.iter().any(|tab| tab.path == path) {
                    app.files.set_diagnostics(
                        &path,
                        nav::diagnostics_from_values(&path, &event.diagnostics),
                    );
                }
            }
            nav::Event::State(event)
                if app.files.folder.as_deref() == Some(&event.folder)
                    && app.files.active_path().is_some_and(|path| {
                        dawsha_lsp::types::Language::for_path(path) == Some(event.state.language)
                    }) =>
            {
                app.files.language_status = Some(nav::status_text(&event.state));
                app.files.language_can_install = event.state.can_install == Some(true);
            }
            _ => {}
        }
    }
    if app.files.mode == crate::files_ui::FilesMode::Debug
        && !app.files.debug.loading
        && app.files.debug.configs.is_empty()
        && app.files.debug.error.is_none()
    {
        app.files.debug.loading = true;
        if let Some(folder) = folder.clone() {
            let runtime = debug_runtime::DebugRuntime::for_app(app);
            return debug::read(folder, runtime);
        }
    }
    let events = app
        .files
        .testing
        .events
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default();
    for event in events {
        app.files.testing.apply_event(event);
    }
    if app.files.mode == crate::files_ui::FilesMode::Profiler
        && app.files.profiler.counters_running
        && !app.files.profiler.counter_read_pending
        && app
            .files
            .profiler
            .counter_due
            .is_some_and(|due| due <= std::time::Instant::now())
    {
        app.files.profiler.counter_read_pending = true;
        app.files.profiler.counter_due = None;
        let service = app.files.profiler.service();
        let after = app.files.profiler.counter_seq;
        return Task::perform(async move { service.counters_read(after) }, |read| {
            wrap(FilesMsg::ProfilerCountersRead(read))
        });
    }
    let Some(folder) = folder else {
        app.files.file_log_request = None;
        return Task::none();
    };
    if matches!(
        app.files.mode,
        crate::files_ui::FilesMode::Explorer | crate::files_ui::FilesMode::Search
    ) {
        if let Some(path) = app.files.active_path() {
            let is_current = app.files.file_log_request.as_ref().is_some_and(
                |(requested_folder, requested_path)| {
                    requested_folder == &folder && requested_path == path
                },
            );
            if !is_current {
                let current = (folder.clone(), path.to_string());
                app.files.file_log_request = Some(current.clone());
                let (request_folder, request_path) = current;
                let read_folder = request_folder.clone();
                let read_path = request_path.clone();
                return Task::perform(
                    async move { file_history::read(&read_folder, &read_path) },
                    move |result| {
                        wrap(FilesMsg::FileLogRead {
                            folder: request_folder,
                            path: request_path,
                            result,
                        })
                    },
                );
            }
        }
    } else if app.files.mode != crate::files_ui::FilesMode::Debug {
        app.files.file_log_request = None;
    }
    if app.files.watch.is_none() {
        start_watch(&mut app.files, &folder);
    }
    if let Some(error) = take_watch_error(&app.files) {
        app.files.notice = Some(error);
    }
    let changed = app.files.changed.load(Ordering::SeqCst);
    let unlisted = app.files.listing.is_none() && app.files.error.is_none();
    if !app.files.loading && (changed || unlisted) {
        app.files.changed.store(false, Ordering::SeqCst);
        let reread = disk::check(&app.files);
        return Task::batch([list(&mut app.files, folder), reread]);
    }
    Task::none()
}

fn sync_navigation(state: &mut FilesState) {
    let Some(folder) = state.folder.clone() else {
        return;
    };
    let open_paths: std::collections::HashSet<String> = state
        .tabs
        .iter()
        .filter(|tab| state.editors.contains_key(&tab.path))
        .map(|tab| tab.path.clone())
        .collect();
    let closed: Vec<String> = state
        .navigation_text
        .keys()
        .filter(|path| !open_paths.contains(*path))
        .cloned()
        .collect();
    for path in closed {
        nav::close(&folder, &path);
        state.navigation_text.remove(&path);
        state.clear_diagnostics(&path);
    }
    for path in open_paths {
        let Some(document) = state.editors.get(&path) else {
            continue;
        };
        let text = document.editor.text();
        let previous = state.navigation_text.get(&path);
        if previous.is_some_and(|(old, _)| old == &text) {
            continue;
        }
        let version = previous.map_or(1, |(_, version)| version.saturating_add(1));
        if let Some(server_state) =
            nav::open_or_change(&folder, &path, version, &text, previous.is_some())
        {
            if state.active_path() == Some(path.as_str()) {
                state.language_status = Some(nav::status_text(&server_state));
                state.language_can_install = server_state.can_install == Some(true);
            }
        }
        state.navigation_text.insert(path, (text, version));
    }
}

fn start_watch(state: &mut FilesState, folder: &str) {
    let changed = Arc::clone(&state.changed);
    let failed = Arc::clone(&state.watch_error);
    let on_error: ErrorFn = Box::new(move |_| {
        if let Ok(mut slot) = failed.lock() {
            *slot = Some(WATCH_FAILED.to_string());
        }
    });
    state.watch = Some(watch_project(
        Path::new(folder),
        Box::new(move |_| changed.store(true, Ordering::SeqCst)),
        DEBOUNCE,
        on_error,
        MAX_PENDING,
    ));
}

fn take_watch_error(state: &FilesState) -> Option<String> {
    state
        .watch_error
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
}

fn list(state: &mut FilesState, folder: String) -> Task<Msg> {
    state.loading = true;
    let show_ignored = state.show_ignored;
    let key = folder.clone();
    Task::perform(
        async move { list_project(&folder, show_ignored) },
        move |result| wrap(FilesMsg::Listed(key.clone(), result)),
    )
}

fn refresh(app: &mut App) -> Task<Msg> {
    match app.files.folder.clone() {
        Some(folder) => list(&mut app.files, folder),
        None => Task::none(),
    }
}

/// Applies one message of the Files layout.
pub(super) fn files_update(app: &mut App, message: FilesMsg) -> Task<Msg> {
    let active_folder = app.files.folder.clone();
    let (folder, message) = match message {
        FilesMsg::FolderDone(folder, message) => (folder, *message),
        message => {
            let Some(folder) = active_folder.clone() else {
                return files_update_inner(app, message);
            };
            return tag_folder_task(files_update_inner(app, message), folder);
        }
    };
    if active_folder.as_deref() != Some(folder.as_str()) {
        let retained = app.files.folder_states.contains_key(&folder);
        if !retained {
            return Task::none();
        }
        app.files.set_folder(Some(folder.clone()));
    }
    let task = tag_folder_task(files_update_inner(app, message), folder);
    if active_folder.as_deref() != app.files.folder.as_deref() {
        app.files.set_folder(active_folder);
    }
    task
}

fn tag_folder_task(task: Task<Msg>, folder: String) -> Task<Msg> {
    task.map(move |message| match message {
        Msg::Files(message) => Msg::Files(FilesMsg::FolderDone(folder.clone(), Box::new(message))),
        other => other,
    })
}

fn files_update_inner(app: &mut App, message: FilesMsg) -> Task<Msg> {
    if matches!(&message, FilesMsg::FolderDone(_, _)) {
        return files_update(app, message);
    }
    if let FilesMsg::FileLogRead {
        folder,
        path,
        result,
    } = &message
    {
        if app.files.file_log_request.as_ref() == Some(&(folder.clone(), path.clone())) {
            app.files.file_log = Some((folder.clone(), path.clone(), result.clone()));
        }
        return Task::none();
    }
    if let Some(task) = debug::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = profiler::update(app, message.clone()) {
        return task;
    }
    if matches!(
        &message,
        FilesMsg::ScmRefresh
            | FilesMsg::ScmFolderDone(_, _)
            | FilesMsg::ScmDone(_)
            | FilesMsg::ScmSelect(_)
            | FilesMsg::ScmMessage(_)
            | FilesMsg::ScmLayout
            | FilesMsg::ScmHunkAction(_, _, _)
            | FilesMsg::ScmHunkConfirm(_)
            | FilesMsg::ScmAction(_)
            | FilesMsg::ScmDiscardConfirm(_)
            | FilesMsg::ScmReplacePreview
            | FilesMsg::ScmReplacePreviewDone(_)
            | FilesMsg::ScmReplacement(_)
            | FilesMsg::ScmReplaceAll
            | FilesMsg::ScmReplaceDone(_)
            | FilesMsg::ScmOpenConflict(_)
            | FilesMsg::ScmResolveConflict(_, _)
            | FilesMsg::ScmSaveConflict
            | FilesMsg::ScmCancelConflict
            | FilesMsg::ScmConflictDone(_)
            | FilesMsg::ScmConflictSaved(_)
            | FilesMsg::ScmQuick(_)
            | FilesMsg::ScmBranches
            | FilesMsg::ScmSwitchCheckDone(_, _)
            | FilesMsg::ScmBranchesDone(_)
            | FilesMsg::ScmBranchName(_)
            | FilesMsg::ScmSwitchConfirm(_)
            | FilesMsg::ScmDirtyReport
            | FilesMsg::ScmDirtyReportDone(_)
            | FilesMsg::ScmUntrackedFolders
            | FilesMsg::ScmUntrackedFoldersDone(_)
            | FilesMsg::ScmIgnoreFolder(_)
            | FilesMsg::ScmIgnoreDone(_)
            | FilesMsg::ScmHistoryLoad(_)
            | FilesMsg::ScmHistoryDone(_, _)
            | FilesMsg::ScmCommitLoad(_, _)
            | FilesMsg::ScmCommitDone(_, _, _)
            | FilesMsg::ScmBaseline
            | FilesMsg::ScmBaselineDone(_)
            | FilesMsg::ScmBaselineStatusDone(_, _)
            | FilesMsg::ScmSinceSelect(_)
            | FilesMsg::ScmSinceDone(_, _)
            | FilesMsg::ImageBaseLoad(_)
            | FilesMsg::ImageBaseDone(_, _)
    ) {
        return scm::update(app, message);
    }
    if let Some(task) = explorer::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = editor_tabs::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = search::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = navigation::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = stale::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = testing_profiler::update(app, message.clone()) {
        return task;
    }
    match message {
        FilesMsg::SetMode(mode) => {
            let was_profiler = app.files.mode == crate::files_ui::FilesMode::Profiler;
            app.files.mode = mode;
            if was_profiler && mode != crate::files_ui::FilesMode::Profiler {
                app.files.profiler.counters_running = false;
                app.files.profiler.counter_due = None;
                if let Some(service) = &app.files.profiler.service {
                    service.counters_stop();
                }
            }
            if mode == crate::files_ui::FilesMode::Debug {
                return debug::update(app, FilesMsg::DebugRead).unwrap_or_else(Task::none);
            }
            if mode == crate::files_ui::FilesMode::SourceControl {
                return Task::batch([
                    scm::update(app, FilesMsg::ScmRefresh),
                    scm::update(app, FilesMsg::ScmBranches),
                    scm::update(app, FilesMsg::ScmUntrackedFolders),
                    scm::update(app, FilesMsg::ScmDirtyReport),
                ]);
            }
        }
        FilesMsg::DismissNotice => app.files.notice = None,
        _ => {}
    }
    Task::none()
}
