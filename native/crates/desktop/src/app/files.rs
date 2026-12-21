//! The Files layout's glue: the project listed when the view shows and after changes, the watch of the folder, the
//! explorer and search actions, and the reads and writes behind them. Each disk read and write runs off the window's
//! thread; the state changes themselves are in `files_ui`.

#[path = "files/debug.rs"]
mod debug;
pub mod editor;
mod editor_ops;
pub mod nav;
#[path = "files/ops.rs"]
mod ops;
#[path = "files/scm.rs"]
pub mod scm;
use ops::{ask_new, confirm, set_dialog_text, written};

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use dawsha_files::{
    list_project, name_of, search_files, watch_project, ErrorFn, DEBOUNCE, MAX_PENDING,
};
use dawsha_testing::model::{TestRunRequest, TestScope};
use iced::widget::scrollable::AbsoluteOffset;
use iced::Task;

use super::{App, Layout, Msg};
use crate::files_load::{read_editor, ViewFile};
use crate::files_ui::{
    viewer_id, Dialog, FilesMsg, FilesState, SearchOption, TabBody, LINE_HEIGHT,
};

/// What the watch tells the user when it cannot see the project's changes.
const WATCH_FAILED: &str = "The project's changes are not seen live. Use Refresh to read them.";

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// The folder the Files view shows: the focused session's folder, or the folder picked in the top bar.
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
        return list(&mut app.files, folder);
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
    if let Some(task) = debug::update(app, message.clone()) {
        return task;
    }
    match message {
        FilesMsg::ScmRefresh
        | FilesMsg::ScmDone(_)
        | FilesMsg::ScmSelect(_)
        | FilesMsg::ScmMessage(_)
        | FilesMsg::ScmLayout
        | FilesMsg::ScmAction(_)
        | FilesMsg::ScmDiscardConfirm(_) => return scm::update(app, message),
        FilesMsg::ScmReplacePreview
        | FilesMsg::ScmReplacePreviewDone(_)
        | FilesMsg::ScmReplacement(_)
        | FilesMsg::ScmReplaceAll
        | FilesMsg::ScmReplaceDone(_)
        | FilesMsg::ScmOpenConflict(_)
        | FilesMsg::ScmResolveConflict(_, _)
        | FilesMsg::ScmSaveConflict
        | FilesMsg::ScmCancelConflict
        | FilesMsg::ScmConflictDone(_)
        | FilesMsg::ScmConflictSaved(_) => return scm::update(app, message),
        FilesMsg::Listed(folder, result) => listed(&mut app.files, &folder, result),
        FilesMsg::Refresh => return refresh(app),
        FilesMsg::ToggleFolder(path) => {
            app.files.select(&path);
            app.files.toggle_folder(&path);
        }
        FilesMsg::Select(path) => app.files.select(&path),
        FilesMsg::Open(path, line) => return open(app, &path, line),
        FilesMsg::ToggleIgnored => {
            app.files.toggle_ignored();
            return refresh(app);
        }
        FilesMsg::SetMode(mode) => {
            app.files.mode = mode;
            if mode == crate::files_ui::FilesMode::Debug {
                return debug::update(app, FilesMsg::DebugRead).unwrap_or_else(Task::none);
            }
            if mode == crate::files_ui::FilesMode::SourceControl {
                return scm::update(app, FilesMsg::ScmRefresh);
            }
        }
        FilesMsg::ActivateTab(index) => {
            if index < app.files.tabs.len() {
                app.files.active = Some(index);
                app.files.editor_focus = true;
            }
        }
        FilesMsg::CloseTab(index) => editor_ops::close_tab(app, index),
        FilesMsg::Viewed(path, result) => return viewed(app, &path, result),
        FilesMsg::EditorLoaded(path, result) => match result {
            Ok(document) => {
                app.files.editors.insert(path, document);
                app.files.editor_focus = true;
            }
            Err(error) => app.files.set_tab_body(&path, TabBody::Failed(error)),
        },
        FilesMsg::SaveActive => return editor_ops::save_active(app),
        FilesMsg::EditorPaste(text) => {
            if let Some(document) = editor::active_document_mut(&mut app.files) {
                let _ = document.editor.insert_text(&text);
            }
        }
        FilesMsg::FindQuery(text) => app.files.find_query = text,
        FilesMsg::FindReplacement(text) => app.files.find_replacement = text,
        FilesMsg::FindNext => editor_ops::find_next(&mut app.files),
        FilesMsg::FindReplace => editor_ops::replace_current(&mut app.files),
        FilesMsg::FindReplaceAll => editor_ops::replace_all(&mut app.files),
        FilesMsg::FindClose => app.files.find_open = false,
        FilesMsg::EditorPointerMoved(point) => editor_ops::pointer_moved(app, point),
        FilesMsg::EditorPointerPressed => editor_ops::pointer_pressed(app),
        FilesMsg::EditorPointerReleased => app.files.editor_drag_anchor = None,
        FilesMsg::EditorSaved(path, result) => return editor_ops::saved(app, &path, result),
        FilesMsg::CloseChoice(choice) => return editor_ops::close_choice(app, choice),
        FilesMsg::SearchText(text) => {
            app.files.search.query = text;
            return search(app);
        }
        FilesMsg::SearchIncludeText(text) => {
            app.files.search.include = text;
            return search(app);
        }
        FilesMsg::SearchToggle(option) => {
            toggle_option(&mut app.files, option);
            return search(app);
        }
        FilesMsg::SearchSubmit => return search(app),
        FilesMsg::SearchDone(run, result) => search_done(&mut app.files, run, result),
        FilesMsg::AskNew(kind) => ask_new(&mut app.files, kind),
        FilesMsg::AskRename(path) => {
            let name = name_of(&path).to_string();
            app.files.dialog = Some(Dialog::Rename {
                path,
                name,
                error: None,
            });
        }
        FilesMsg::AskMove(path) => {
            app.files.dialog = Some(Dialog::Move {
                path,
                destination: String::new(),
                error: None,
            });
        }
        FilesMsg::AskDelete(path, kind) => app.files.dialog = Some(Dialog::Delete { path, kind }),
        FilesMsg::DialogText(text) => set_dialog_text(&mut app.files, text),
        FilesMsg::DialogConfirm => return confirm(app),
        FilesMsg::DialogCancel => app.files.dialog = None,
        FilesMsg::Written(result) => return written(app, result),
        FilesMsg::DismissNotice => app.files.notice = None,
        FilesMsg::NavigationDiagnostics(path, diagnostics) => {
            if app.files.tabs.iter().any(|tab| tab.path == path) {
                app.files.set_diagnostics(&path, diagnostics);
            }
        }
        FilesMsg::NavigationState(status) => app.files.language_status = status,
        FilesMsg::DebugRead
        | FilesMsg::DebugLoaded(_, _)
        | FilesMsg::DebugSelect(_)
        | FilesMsg::DebugAdd
        | FilesMsg::DebugEdit
        | FilesMsg::DebugAskRemove(_)
        | FilesMsg::DebugConfirmRemove
        | FilesMsg::DebugCancelRemove
        | FilesMsg::DebugConfigField(_, _)
        | FilesMsg::DebugSave
        | FilesMsg::DebugToggleBreakpoint(_, _)
        | FilesMsg::DebugRemoveBreakpoint(_, _)
        | FilesMsg::DebugChanged(_, _) => {}
        FilesMsg::TestingDiscover => return testing_discover(&mut app.files),
        FilesMsg::TestingRunAll => return testing_run(&mut app.files, None),
        FilesMsg::TestingRunOne(id) => return testing_run(&mut app.files, Some(vec![id])),
        FilesMsg::TestingRunFailed => {
            let ids = app.files.testing.failed_ids();
            return testing_run(&mut app.files, Some(ids));
        }
        FilesMsg::TestingCancel => {
            if let (Some(service), Some(run_id)) =
                (&app.files.testing.service, &app.files.testing.run_id)
            {
                service.cancel(run_id);
            }
        }
        FilesMsg::TestingCoverage(enabled) => app.files.testing.coverage = enabled,
        FilesMsg::TestingDiscovered(result) => {
            app.files.testing.discovering = false;
            match result {
                Ok(discovery) => {
                    app.files.testing.add_tests(discovery.tests);
                    app.files.testing.message = if discovery.truncated {
                        Some("The test list was shortened.".into())
                    } else {
                        None
                    };
                }
                Err(error) => app.files.testing.message = Some(error),
            }
        }
        FilesMsg::TestingEvent(event) => app.files.testing.apply_event(event),
        FilesMsg::ProfilerRefresh => return profiler_refresh(&mut app.files),
        FilesMsg::ProfilerLoaded(status, processes, traces, heaps) => {
            app.files.profiler.busy = false;
            match status {
                Ok(value) => app.files.profiler.status = Some(value),
                Err(error) => app.files.profiler.message = Some(error),
            }
            match processes {
                Ok(value) => {
                    app.files.profiler.processes = value;
                    if app.files.profiler.selected_pid.is_some_and(|pid| {
                        !app.files
                            .profiler
                            .processes
                            .iter()
                            .any(|process| process.pid == pid)
                    }) {
                        app.files.profiler.selected_pid = None;
                    }
                }
                Err(error) => app.files.profiler.message = Some(error),
            }
            app.files.profiler.traces = traces;
            app.files.profiler.heaps = heaps;
        }
        FilesMsg::ProfilerInstall(tool) => {
            let service = app.files.profiler.service();
            app.files.profiler.busy = true;
            return Task::perform(async move { service.install(tool) }, |result| {
                wrap(FilesMsg::ProfilerInstalled(result))
            });
        }
        FilesMsg::ProfilerSelect(pid) => app.files.profiler.selected_pid = Some(pid),
        FilesMsg::ProfilerInstalled(result) => {
            app.files.profiler.busy = false;
            app.files.profiler.message = result
                .err()
                .or_else(|| Some("Profiler tool installed.".into()));
            return profiler_refresh(&mut app.files);
        }
    }
    Task::none()
}

fn profiler_refresh(state: &mut FilesState) -> Task<Msg> {
    state.profiler.busy = true;
    let service = state.profiler.service();
    Task::perform(
        async move {
            (
                Ok(service.status()),
                service.processes(),
                service.traces(),
                service.heap_list(),
            )
        },
        |(status, processes, traces, heaps)| {
            wrap(FilesMsg::ProfilerLoaded(status, processes, traces, heaps))
        },
    )
}

fn testing_discover(state: &mut FilesState) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        state.testing.message = Some("Choose a folder first.".to_owned());
        return Task::none();
    };
    state.testing.discovering = true;
    state.testing.message = Some("Discovering tests…".to_owned());
    let service = state.testing.service();
    Task::perform(async move { service.discover(&folder) }, |result| {
        wrap(FilesMsg::TestingDiscovered(result))
    })
}

fn testing_run(state: &mut FilesState, ids: Option<Vec<String>>) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        state.testing.message = Some("Choose a folder first.".to_owned());
        return Task::none();
    };
    if ids.as_ref().is_some_and(Vec::is_empty) {
        state.testing.message = Some("There are no failed tests to run.".to_owned());
        return Task::none();
    }
    let run_id = format!("native-{}", crate::services_ui::now_millis());
    let scope = ids.clone().map_or(TestScope::All, TestScope::Ids);
    let tests = ids.map_or_else(
        || state.testing.tests.clone(),
        |selected| {
            state
                .testing
                .tests
                .iter()
                .filter(|test| selected.contains(&test.id))
                .cloned()
                .collect()
        },
    );
    let request = TestRunRequest {
        folder,
        run_id: run_id.clone(),
        scope,
        coverage: state.testing.coverage,
        tests,
        whole_files: Vec::new(),
    };
    let service = state.testing.service();
    state.testing.running = true;
    state.testing.run_id = Some(run_id.clone());
    state.testing.results.clear();
    state.testing.message = Some("Running the tests".to_owned());
    Task::perform(async move { service.run(request) }, move |result| {
        let done = result.err().map(|error| dawsha_testing::model::RunDone {
            ok: false,
            cancelled: false,
            error: Some(error),
            coverage: false,
        });
        wrap(FilesMsg::TestingEvent(dawsha_testing::model::TestEvent {
            run_id,
            done,
            ..dawsha_testing::model::TestEvent::default()
        }))
    })
}

fn listed(
    state: &mut FilesState,
    folder: &str,
    result: Result<dawsha_files::ExplorerListing, String>,
) {
    if state.folder.as_deref() != Some(folder) {
        return;
    }
    state.loading = false;
    match result {
        Ok(listing) => {
            state.listing = Some(listing);
            state.error = None;
        }
        Err(error) => {
            state.listing = None;
            state.error = Some(error);
        }
    }
}

fn open(app: &mut App, path: &str, line: Option<usize>) -> Task<Msg> {
    app.files.select(path);
    let (index, new) = app.files.open_tab(path, line);
    if new {
        return read_tab(app, path);
    }
    scroll_to_line(&app.files, index)
}

fn read_tab(app: &App, path: &str) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let path = path.to_string();
    let key = path.clone();
    Task::perform(async move { read_editor(&folder, &path) }, move |result| {
        wrap(FilesMsg::EditorLoaded(key.clone(), result))
    })
}

fn viewed(app: &mut App, path: &str, result: Result<ViewFile, String>) -> Task<Msg> {
    let body = match result {
        Ok(file) => TabBody::Ready(file),
        Err(error) => TabBody::Failed(error),
    };
    app.files.set_tab_body(path, body);
    match app.files.tabs.iter().position(|tab| tab.path == path) {
        Some(index) => scroll_to_line(&app.files, index),
        None => Task::none(),
    }
}

/// Scrolls the viewer so a search hit's line is at the top, once the tab shows its file.
fn scroll_to_line(state: &FilesState, index: usize) -> Task<Msg> {
    let Some(tab) = state.tabs.get(index) else {
        return Task::none();
    };
    match (&tab.body, tab.line) {
        (TabBody::Ready(_), Some(line)) => {
            let y = line.saturating_sub(1) as f32 * LINE_HEIGHT;
            iced::widget::operation::scroll_to(
                viewer_id(),
                AbsoluteOffset {
                    x: Some(0.0),
                    y: Some(y),
                },
            )
        }
        _ => Task::none(),
    }
}

fn toggle_option(state: &mut FilesState, option: SearchOption) {
    let form = &mut state.search;
    match option {
        SearchOption::MatchCase => form.match_case = !form.match_case,
        SearchOption::WholeWord => form.whole_word = !form.whole_word,
        SearchOption::Regex => form.regex = !form.regex,
    }
}

fn search(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.search_run += 1;
    let run = app.files.search_run;
    let request = app.files.search.request();
    if request.query.trim().is_empty() {
        app.files.results = None;
        app.files.search_error = None;
        app.files.searching = false;
        return Task::none();
    }
    app.files.searching = true;
    Task::perform(
        async move { search_files(&folder, request) },
        move |result| wrap(FilesMsg::SearchDone(run, result)),
    )
}

fn search_done(
    state: &mut FilesState,
    run: u64,
    result: Result<dawsha_files::SearchResult, String>,
) {
    if run != state.search_run {
        return;
    }
    state.searching = false;
    match result {
        Ok(found) => {
            state.results = Some(found);
            state.search_error = None;
        }
        Err(error) => {
            state.results = None;
            state.search_error = Some(error);
        }
    }
}
