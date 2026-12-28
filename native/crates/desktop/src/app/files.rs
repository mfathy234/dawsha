//! The Files layout's glue: project watching and message dispatch for the explorer, editor, navigation, tests, and profiler.

mod ask_agent;
pub mod assist;
pub mod assist_lsp;
pub mod breakpoints;
mod config;
mod debug;
pub use debug::PICKER_FIELD;
pub(crate) mod debug_run;
pub(crate) mod debug_runtime;
mod disk;
pub mod editor;
pub mod editor_actions;
pub(super) mod editor_keys;
pub mod editor_marks;
mod editor_ops;
mod editor_tabs;
mod explorer;
pub mod finder;
pub mod git_extras;
pub mod history;
mod local_history;
pub mod nav;
pub mod nav_history;
pub mod nav_rename;
pub mod navigation;
mod ops;
pub mod preview;
mod preview_build;
mod preview_diagram;
mod profiler;
mod rename_ops;
pub mod replace;
pub mod review;
mod review_keys;
mod row_menu;
pub mod scm;
pub mod scm_panel;
mod search;
pub mod shell;
pub mod side_tools;
mod stale;
pub mod term_paths;
mod testing_profiler;
mod timeline;
pub mod touches;
pub mod trash_project;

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

/// Keeps a preview tab for good once it has edits.
pub(super) fn settle_preview(state: &mut FilesState) {
    row_menu::settle_preview(state);
}

pub(super) fn flush_local_history_next(app: &mut App) -> Task<Msg> {
    local_history::flush_next(app)
}

/// Rechecks a clicked path and opens it only when the project probe still finds a regular file.
pub(super) fn open_file_link(
    app: &mut App,
    folder: String,
    file: crate::file_links::FileRef,
) -> Task<Msg> {
    app.file_link_click_number = app.file_link_click_number.saturating_add(1);
    let number = app.file_link_click_number;
    let key_folder = folder.clone();
    let paths = vec![file.path.clone()];
    crate::work::perform(
        async move { dawsha_files::probe_paths(&folder, &paths) },
        move |result| Msg::FileLinkResolved(number, key_folder, file, result),
    )
}

pub(super) fn file_link_resolved(
    app: &mut App,
    number: u64,
    folder: String,
    file: crate::file_links::FileRef,
    result: Result<Vec<dawsha_files::ProbeEntry>, String>,
) -> Task<Msg> {
    if number != app.file_link_click_number {
        return Task::none();
    }
    if app.files.folder.is_some() && !app.files.shows_folder(Some(&folder)) {
        return Task::none();
    }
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

pub fn go_to_id() -> iced::widget::Id {
    iced::widget::Id::new("files-go-to")
}

/// Inserts the paths of one native drop gesture through the same route as clipboard text.
pub(super) fn drop_files(app: &mut App, paths: Vec<std::path::PathBuf>) -> Task<Msg> {
    let chat = app.chat_shown();
    let pane_index = if chat {
        app.chat.active_session().and_then(|session| {
            app.panes
                .iter()
                .position(|pane| pane.snapshot.session == session)
        })
    } else {
        Some(app.focused)
    };
    let Some(pane_index) = pane_index else {
        app.status = "Choose an active session before dropping files.".to_string();
        return Task::none();
    };
    let Some(pane) = app.panes.get(pane_index) else {
        app.status = "The session for this drop is no longer available.".to_string();
        return Task::none();
    };
    let session = pane.snapshot.session;
    let shell_pane = !chat && pane.kind == crate::pane::Kind::Shell;
    let syntax = shell_syntax(app.settings.shell.as_deref());
    app.drop_request_number = app.drop_request_number.saturating_add(1);
    let number = app.drop_request_number;
    crate::work::perform(
        async move { crate::file_drop::drop_paste_text(&paths, shell_pane, syntax) },
        move |result| Msg::DropPasted {
            number,
            session,
            pane: pane_index,
            chat,
            result,
        },
    )
}

pub(super) fn shell_syntax(command: Option<&str>) -> crate::file_drop::ShellSyntax {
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
    let focused = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    if let Some((_, folder)) = app
        .files_choice
        .as_ref()
        .filter(|(session, _)| *session == focused)
    {
        return Some(folder.clone());
    }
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
    let task = match folder {
        Some(folder) => tag_folder_task(task, folder),
        None => task,
    };
    shell::settle_split(&mut app.files);
    let follow = shell::follow_tick(app);
    Task::batch([
        task,
        follow_preview(app),
        follow,
        breakpoints::follow(app),
        breakpoints::load_once(app),
    ])
}

fn files_tick_inner(app: &mut App) -> Task<Msg> {
    if !app.files.nav_lookup_visible
        && app.files.nav_request_id.is_some()
        && app
            .files
            .nav_lookup_started
            .is_some_and(|started| started.elapsed() >= std::time::Duration::from_millis(400))
    {
        app.files.nav_lookup_visible = true;
    }
    if app.layout != Layout::Files {
        app.files.bottom_panel_drag_start = None;
        app.files.column_drag_start = None;
        if app.files.profiler.counters_running {
            profiler::stop_counters(&mut app.files);
            app.files.profiler.resume_counters = true;
        }
        return Task::none();
    }
    let refresh_outline = app
        .files
        .last_editor_input
        .is_some_and(|at| at.elapsed() >= std::time::Duration::from_millis(400));
    if refresh_outline {
        if let Some(document) = editor::active_document_for_editing(&mut app.files) {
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
    app.files.set_folder(folder.clone());
    if let Some(task) = local_history::follow_active_file(app) {
        return task;
    }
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
    if refresh_outline {
        return navigation::outline_refresh(app);
    }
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
        && !app.files.debug.loaded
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
    if std::mem::take(&mut app.files.profiler.resume_counters)
        && app.files.mode == crate::files_ui::FilesMode::Profiler
    {
        return profiler::show(&mut app.files);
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
        return crate::work::perform(async move { service.counters_read(after) }, |read| {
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
        if changed {
            preview::disk_changed(&mut app.files);
            app.file_link_generation = app.file_link_generation.saturating_add(1);
            app.file_link_cache.invalidate_root(&folder);
            app.file_link_pending.retain(|(root, _)| root != &folder);
            app.file_link_pane_seq
                .retain(|_, (root, _)| root != &folder);
        }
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
    crate::work::perform(
        async move { list_project(&folder, show_ignored) },
        move |result| wrap(FilesMsg::Listed(key.clone(), result)),
    )
}

fn refresh(app: &mut App) -> Task<Msg> {
    match app.files.folder.clone() {
        Some(folder) => {
            let listed = list(&mut app.files, folder);
            Task::batch([listed, side_tools::ensure(app)])
        }
        None => Task::none(),
    }
}

/// Applies one message of the Files layout.
pub(super) fn files_update(app: &mut App, message: FilesMsg) -> Task<Msg> {
    let follows = scm_panel::follows(&message);
    let task = files_update_folder(app, message);
    let task = Task::batch([task, follow_preview(app), breakpoints::follow(app)]);
    if follows {
        Task::batch([task, scm_panel::follow(app)])
    } else {
        task
    }
}

fn follow_preview(app: &mut App) -> Task<Msg> {
    let task = preview::follow(app);
    match app.files.folder.clone() {
        Some(folder) => tag_folder_task(task, folder),
        None => task,
    }
}

fn files_update_folder(app: &mut App, message: FilesMsg) -> Task<Msg> {
    let (folder, message) = match message {
        FilesMsg::FolderDone(folder, message) => (folder, *message),
        message => {
            let Some(folder) = app.files.folder.clone() else {
                return files_update_inner(app, message);
            };
            return update_shown(app, message, folder);
        }
    };
    if app.files.shows_folder(Some(&folder)) {
        return update_shown(app, message, folder);
    }
    let Some(shown) = app.files.borrow_folder(&folder) else {
        return Task::none();
    };
    let task = tag_folder_task(files_update_inner(app, message), folder);
    app.files.return_folder(shown);
    task
}

/// Handles a message of the shown folder. The answers go to the folder shown afterwards: a message that opens another
/// checkout asks for that one's files.
fn update_shown(app: &mut App, message: FilesMsg, folder: String) -> Task<Msg> {
    let task = files_update_inner(app, message);
    let folder = app.files.folder.clone().unwrap_or(folder);
    tag_folder_task(task, folder)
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
    let message = match message {
        FilesMsg::FileAction(action, path) => {
            let Some(folder) = app.files.folder.clone() else {
                app.files.notice = Some("Choose a project folder first.".to_string());
                return Task::none();
            };
            app.files.action_request_number = app.files.action_request_number.saturating_add(1);
            let number = app.files.action_request_number;
            let request_folder = folder.clone();
            let launcher = app.file_launcher.clone();
            return crate::work::perform(
                async move {
                    crate::file_actions::run_file_action(
                        launcher.as_ref(),
                        Path::new(&folder),
                        path.as_deref(),
                        &action,
                    )
                },
                move |result| {
                    Msg::Files(FilesMsg::FileActionFinished(number, request_folder, result))
                },
            );
        }
        FilesMsg::FileActionFinished(number, folder, result) => {
            if number != app.files.action_request_number || !app.files.shows_folder(Some(&folder)) {
                return Task::none();
            }
            app.files.notice = Some(
                result.map_or_else(|error| error, |_| "Opened the selected path.".to_string()),
            );
            return Task::none();
        }
        FilesMsg::PathRan(result) => {
            if let Err(error) = result {
                app.status = error;
            }
            return Task::none();
        }
        other => other,
    };
    if let FilesMsg::Preview(message) = message {
        return preview::update(app, message);
    }
    if let FilesMsg::ToolTab(message) = message {
        return side_tools::update(app, message);
    }
    if let Some(task) = row_menu::update(app, message.clone()) {
        return task;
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
            | FilesMsg::Scm(_)
    ) {
        return scm::update(app, message);
    }
    if let Some(task) = explorer::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = editor_tabs::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = local_history::update(app, message.clone()) {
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
    if let Some(task) = stale::update(app, message.clone()) {
        return task;
    }
    if let Some(task) = testing_profiler::update(app, message.clone()) {
        return task;
    }
    match message {
        FilesMsg::FocusFileFilter => {
            return finder::open(
                app,
                crate::files_shell::FinderMode::Quick,
                Default::default(),
                String::new(),
            );
        }
        FilesMsg::Shell(message) => {
            let task = shell::update(app, message);
            shell::settle_split(&mut app.files);
            return task;
        }
        FilesMsg::BottomPanelSelect(tab) => {
            app.files.bottom_panel = tab;
            app.files.bottom_panel_open = true;
            app.files.tabs_menu = None;
            save_panel_settings(app);
            let ready = side_tools::ensure(app);
            if tab == crate::files_ui::FilesBottomPanel::Browser {
                return Task::batch([
                    ready,
                    iced::widget::operation::focus(crate::browser_ui::address_id()),
                ]);
            }
            return ready;
        }
        FilesMsg::BottomPanelToggle => {
            app.files.bottom_panel_open = !app.files.bottom_panel_open;
            save_panel_settings(app);
            return side_tools::ensure(app);
        }
        FilesMsg::BottomPanelResizeStart => {
            if app.files.bottom_panel_open {
                app.files.bottom_panel_drag_start =
                    Some((app.cursor_position.y, bottom_panel_shown(app)));
            }
        }
        FilesMsg::BottomPanelResizeEnd => {
            if app.files.bottom_panel_drag_start.take().is_some() {
                save_panel_settings(app);
            }
        }
        FilesMsg::TabHover(index) => app.files.tab_hover = index,
        FilesMsg::TabPress => app.files.tab_drag = app.files.tab_hover,
        FilesMsg::DragEnd => {
            shell::drag_end(app);
            drop_tab(&mut app.files);
            let panel_dragged = app.files.bottom_panel_drag_start.take().is_some();
            let column_dragged = app.files.column_drag_start.take().is_some();
            if panel_dragged || column_dragged {
                save_panel_settings(app);
            }
        }
        FilesMsg::ColumnResizeStart(splitter) => {
            app.files.column_drag_start = Some((
                splitter,
                app.cursor_position.x,
                app.files.explorer_width,
                app.files.inspector_width,
            ));
        }
        FilesMsg::ColumnResizeEnd => {
            if app.files.column_drag_start.take().is_some() {
                save_panel_settings(app);
            }
        }
        FilesMsg::InspectorSelect(tab) => {
            app.files.inspector_tab = tab;
            return match tab {
                crate::files_ui::FilesInspectorTab::Outline => navigation::outline_refresh(app),
                crate::files_ui::FilesInspectorTab::Activity => local_history::refresh(app),
            };
        }
        FilesMsg::InspectorToggle => {
            app.files.inspector_hidden = !app.files.inspector_hidden;
            shell::save(app);
        }
        FilesMsg::EncodingMenuToggle => {
            app.files.encoding_menu_open = !app.files.encoding_menu_open;
        }
        FilesMsg::PathMenuToggle => app.files.path_menu_open = !app.files.path_menu_open,
        FilesMsg::ProfilerAsk => return super::ask_profiler(app),
        FilesMsg::SetMode(mode) => {
            app.files.path_menu_open = false;
            app.files.shell.explorer_hidden = false;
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
                app.files.profiler.target_open = false;
                profiler::stop_counters(&mut app.files);
            }
            if mode == crate::files_ui::FilesMode::Profiler {
                return if app.files.profiler.loaded_folder != app.files.folder {
                    testing_profiler::profiler_refresh(&mut app.files)
                } else {
                    profiler::show(&mut app.files)
                };
            }
            if mode == crate::files_ui::FilesMode::Debug {
                let run = FilesMsg::BottomPanelSelect(crate::files_ui::FilesBottomPanel::Run);
                let panel = super::update(app, Msg::Files(run));
                let read = debug::update(app, FilesMsg::DebugRead).unwrap_or_else(Task::none);
                return Task::batch([panel, read]);
            }
            if mode == crate::files_ui::FilesMode::SourceControl {
                return Task::batch([
                    scm::update(app, FilesMsg::ScmRefresh),
                    scm::update(app, FilesMsg::ScmBranches),
                    scm::update(app, FilesMsg::ScmUntrackedFolders),
                    scm::update(app, FilesMsg::ScmDirtyReport),
                ]);
            }
            if mode == crate::files_ui::FilesMode::History {
                return local_history::refresh(app);
            }
            if mode == crate::files_ui::FilesMode::Config {
                return config::refresh_config(app);
            }
            if mode == crate::files_ui::FilesMode::Workspaces {
                return config::refresh_workspaces(app);
            }
        }
        FilesMsg::DismissNotice => app.files.notice = None,
        FilesMsg::AskAgent => {
            app.files.path_menu_open = false;
            return ask_agent::ask_agent(app);
        }
        FilesMsg::AskAgentDone(run, folder, path, result) => {
            if run != app.files.ask_agent_run
                || app.files.folder.as_deref() != Some(folder.as_str())
                || app.files.active_path() != Some(path.as_str())
            {
                return Task::none();
            }
            match result {
                Ok(prompt) => {
                    app.files.notice = None;
                    return super::ask::ask(app, prompt, Some(folder), true);
                }
                Err(error) => app.files.notice = Some(error),
            }
        }
        _ => {}
    }
    Task::none()
}

/// Windows lower than this keep the bottom panel to a share of the page.
const SHORT_WINDOW: f32 = 900.0;
const SHORT_SHARE: f32 = 0.45;
/// The panel's tab row and edge, above its body.
const PANEL_HEAD: f32 = 39.0;

/// The tallest the bottom panel's body may be now.
pub(crate) fn bottom_panel_max(app: &App) -> f32 {
    let height = app.window.height;
    let max = if height < SHORT_WINDOW {
        (height - app.top_height()) * SHORT_SHARE - PANEL_HEAD
    } else {
        height * 0.7
    };
    max.max(160.0)
}

/// The height the bottom panel's body is drawn at; the saved height is not changed by a short window.
pub(crate) fn bottom_panel_shown(app: &App) -> f32 {
    app.files
        .bottom_panel_height
        .clamp(160.0, bottom_panel_max(app))
}

fn save_panel_settings(app: &mut App) {
    let height = app.files.bottom_panel_height;
    let open = app.files.bottom_panel_open;
    let explorer_width = app.files.explorer_width;
    let inspector_width = app.files.inspector_width;
    super::prefs::change_settings(app, |settings| {
        settings.files_panel_height = height;
        settings.files_panel_open = open;
        settings.files_explorer_width = explorer_width;
        settings.files_inspector_width = inspector_width;
    });
}

/// Moves the dragged tab to the place of the one it was let go on; the open file stays open.
fn drop_tab(state: &mut crate::files_ui::FilesState) {
    let (Some(from), Some(to)) = (state.tab_drag.take(), state.tab_hover) else {
        return;
    };
    if from == to || from >= state.tabs.len() || to >= state.tabs.len() {
        return;
    }
    let active = state.active_path().map(str::to_string);
    let tab = state.tabs.remove(from);
    state.tabs.insert(to, tab);
    state.active = active.and_then(|path| state.tabs.iter().position(|t| t.path == path));
}
