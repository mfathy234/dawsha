//! The Files layout's glue: project watching and message dispatch for the explorer, editor, navigation, tests, and profiler.

mod config;
mod debug;
pub(crate) mod debug_run;
pub(crate) mod debug_runtime;
mod disk;
pub mod editor;
mod editor_ops;
mod editor_tabs;
mod explorer;
mod history;
pub mod nav;
pub mod nav_history;
pub mod nav_rename;
mod navigation;
mod ops;
mod profiler;
mod rename_ops;
pub mod scm;
mod search;
mod testing_profiler;
mod timeline;

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use dawsha_files::{list_project, watch_project, ErrorFn, DEBOUNCE, MAX_PENDING};
use iced::Task;

use super::{App, Layout, Msg};
use crate::files_ui::{FilesMsg, FilesState};

/// The watch tells the user when it cannot see the project's changes.
const WATCH_FAILED: &str = "The project's changes are not seen live. Use Refresh to read them.";

pub(super) fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Rechecks a clicked path and opens it only when the project probe still finds a regular file.
pub(super) fn open_file_link(
    app: &mut App,
    folder: String,
    file: crate::file_links::FileRef,
) -> Task<Msg> {
    let result = dawsha_files::probe_paths(&folder, std::slice::from_ref(&file.path));
    let found = result.ok().and_then(|entries| {
        entries.into_iter().find(|entry| {
            entry.path == file.path && entry.kind == Some(dawsha_files::EntryKind::File)
        })
    });
    if found.is_none() {
        app.status = "That file could not be found in this project.".to_string();
        return Task::none();
    }
    app.layout = Layout::Files;
    app.files.set_folder(Some(folder));
    explorer::open_at(app, &file.path, file.line, file.column)
}

/// Inserts one confined file drop into the active chat draft or focused terminal session.
pub(super) fn drop_file(app: &mut App, path: std::path::PathBuf) -> Task<Msg> {
    if app.dropped_file_count >= 20 {
        return Task::none();
    }
    app.dropped_file_count = app.dropped_file_count.saturating_add(1);
    let chat = app.layout == Layout::Chat;
    let pane = if chat {
        app.chat.active_session().and_then(|session| {
            app.panes
                .iter()
                .find(|pane| pane.snapshot.session == session)
        })
    } else {
        app.panes.get(app.focused)
    };
    let Some((session, folder, shell_pane)) = pane.and_then(|pane| {
        pane.launch.as_ref().map(|launch| {
            (
                pane.snapshot.session,
                launch.cwd.clone(),
                !chat && pane.kind == crate::pane::Kind::Shell,
            )
        })
    }) else {
        return Task::none();
    };
    let syntax = shell_syntax(app.settings.shell.as_deref());
    let text = match crate::file_drop::path_for_file(
        std::path::Path::new(&folder),
        &path,
        shell_pane,
        syntax,
    ) {
        Ok(text) => text,
        Err(error) => {
            app.status = error;
            return Task::none();
        }
    };
    if chat {
        app.chat.draft.push_str(&text);
        return Task::none();
    }
    app.send(dawsha_core::message::Message::Input {
        session,
        bytes: text.into_bytes(),
    });
    Task::none()
}

fn shell_syntax(command: Option<&str>) -> crate::file_drop::ShellSyntax {
    let name = command
        .unwrap_or_default()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name == "cmd" || name == "cmd.exe" {
        crate::file_drop::ShellSyntax::Cmd
    } else if name == "powershell"
        || name == "powershell.exe"
        || name == "pwsh"
        || (name.is_empty() && cfg!(windows))
    {
        crate::file_drop::ShellSyntax::PowerShell
    } else {
        crate::file_drop::ShellSyntax::Posix
    }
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
    }
    app.files.set_folder(folder.clone());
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
            return debug::read(folder);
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
        return Task::none();
    };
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
    let message = match message {
        FilesMsg::FileAction(action, path) => {
            let result = match app.files.folder.as_deref() {
                Some(folder) => crate::file_actions::run_file_action(
                    app.file_launcher.as_ref(),
                    Path::new(folder),
                    path.as_deref(),
                    &action,
                ),
                None => Err("Choose a project folder first.".to_string()),
            };
            app.files.notice = Some(
                result.map_or_else(|error| error, |_| "Opened the selected path.".to_string()),
            );
            return Task::none();
        }
        other => other,
    };
    if let Some(task) = debug::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = profiler::update(app, message.clone()) {
        return task;
    }
    if matches!(
        &message,
        FilesMsg::ScmRefresh
            | FilesMsg::ScmDone(_)
            | FilesMsg::ScmSelect(_)
            | FilesMsg::ScmMessage(_)
            | FilesMsg::ScmLayout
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
    ) {
        return scm::update(app, message);
    }
    if let Some(task) = explorer::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = editor_tabs::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = history::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = config::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = timeline::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = search::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = navigation::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = testing_profiler::update(app, message.clone()) {
        return task;
    }
    match message {
        FilesMsg::SetMode(mode) => {
            let was_profiler = app.files.mode == crate::files_ui::FilesMode::Profiler;
            if app.files.mode == crate::files_ui::FilesMode::Timelines
                && mode != crate::files_ui::FilesMode::Timelines
            {
                if let Some(cancel) = app.files.timeline.search_cancel.take() {
                    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                app.files.timeline.loading = false;
            }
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
                return scm::update(app, FilesMsg::ScmRefresh);
            }
            if mode == crate::files_ui::FilesMode::History {
                return history::refresh(app);
            }
            if mode == crate::files_ui::FilesMode::Config {
                return config::refresh_config(app);
            }
            if mode == crate::files_ui::FilesMode::Workspaces {
                return config::refresh_workspaces(app);
            }
        }
        FilesMsg::DismissNotice => app.files.notice = None,
        _ => {}
    }
    Task::none()
}
