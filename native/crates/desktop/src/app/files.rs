//! The Files layout's glue: the project listed when the view shows and after changes, the watch of the folder, the
//! explorer and search actions, and the reads and writes behind them. Each disk read and write runs off the window's
//! thread; the state changes themselves are in `files_ui`.

#[path = "files/debug.rs"]
mod debug;
#[path = "files/debug_run.rs"]
pub(crate) mod debug_run;
#[path = "files/debug_runtime.rs"]
pub(crate) mod debug_runtime;
pub mod editor;
mod editor_ops;
pub mod nav;
pub mod nav_rename;
#[path = "files/ops.rs"]
mod ops;
#[path = "files/profiler.rs"]
mod profiler;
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
    if let Some(task) = profiler::update(app, message.clone()) {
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
        FilesMsg::EditorPointerMoved(point) => {
            editor_ops::pointer_moved(app, point);
            let Some(index) = app.files.active else {
                return Task::none();
            };
            let Some(tab) = app.files.tabs.get(index) else {
                return Task::none();
            };
            let Some(document) = app.files.editors.get(&tab.path) else {
                return Task::none();
            };
            let offset = editor::map_pointer_offset(
                document.editor.buffer(),
                point,
                app.settings.font_size,
                app.files.editor_scroll_offset,
            );
            app.files.nav_hover_due = Some((tab.path.clone(), offset, std::time::Instant::now()));
            app.files.nav_hover = None;
        }
        FilesMsg::EditorPointerPressed => editor_ops::pointer_pressed(app),
        FilesMsg::EditorPointerReleased => app.files.editor_drag_anchor = None,
        FilesMsg::EditorScrolled(offset, height) => {
            app.files.editor_scroll_offset = offset.max(0.0);
            app.files.editor_viewport_height = height.max(0.0);
        }
        FilesMsg::EditorSaved(path, result) => return editor_ops::saved(app, &path, result),
        FilesMsg::CloseChoice(choice) => return editor_ops::close_choice(app, choice),
        FilesMsg::SearchText(text) => {
            app.files.search.query = text;
            app.files.scm.replace_preview = None;
            return search(app);
        }
        FilesMsg::SearchIncludeText(text) => {
            app.files.search.include = text;
            app.files.scm.replace_preview = None;
            return search(app);
        }
        FilesMsg::SearchToggle(option) => {
            toggle_option(&mut app.files, option);
            app.files.scm.replace_preview = None;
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
        FilesMsg::NavigationGo(kind) => return navigation_go(app, kind),
        FilesMsg::NavigationCalls(direction) => return navigation_calls(app, direction),
        FilesMsg::NavigationHover => return navigation_hover(app),
        FilesMsg::NavigationHoverAt(path, offset) => {
            return navigation_hover_at(app, &path, offset)
        }
        FilesMsg::NavigationOpen(path, line) => return open(app, &path, Some(line)),
        FilesMsg::NavigationDismiss => {
            app.files.nav_panel = None;
            app.files.nav_hover = None;
        }
        FilesMsg::NavigationRenameStart => start_symbol_rename(&mut app.files),
        FilesMsg::NavigationRenameName(name) => {
            if let Some(rename) = &mut app.files.nav_rename {
                rename.new_name = name;
                rename.files = None;
            }
        }
        FilesMsg::NavigationRenamePreview => preview_symbol_rename(&mut app.files),
        FilesMsg::NavigationRenameApply => return apply_symbol_rename(&mut app.files),
        FilesMsg::NavigationRenameCancel => app.files.nav_rename = None,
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
        | FilesMsg::DebugChanged(_, _)
        | FilesMsg::DebugRun
        | FilesMsg::DebugStart
        | FilesMsg::DebugStop
        | FilesMsg::DebugRestart
        | FilesMsg::DebugOutcome(_)
        | FilesMsg::DebugEvent(_)
        | FilesMsg::DebugEvents(_)
        | FilesMsg::DebugStackLoaded(_, _)
        | FilesMsg::DebugScopesLoaded(_, _, _)
        | FilesMsg::DebugVariablesLoaded(_, _, _)
        | FilesMsg::DebugExpandedLoaded(_, _, _)
        | FilesMsg::DebugEvaluated(_, _)
        | FilesMsg::DebugPoll
        | FilesMsg::DebugTrust
        | FilesMsg::DebugTrustCancel
        | FilesMsg::DebugInstall
        | FilesMsg::DebugInstallDone(_)
        | FilesMsg::DebugInstallCancel
        | FilesMsg::DebugControl(_)
        | FilesMsg::DebugFrame(_)
        | FilesMsg::DebugScope(_)
        | FilesMsg::DebugExpand(_)
        | FilesMsg::DebugWatchText(_)
        | FilesMsg::DebugEvaluate
        | FilesMsg::DebugException(_) => {}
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
        FilesMsg::TestingEvent(event) => {
            let load_coverage = event.done.as_ref().is_some_and(|done| done.coverage);
            app.files.testing.apply_event(event);
            if load_coverage {
                return testing_coverage(&mut app.files);
            }
        }
        FilesMsg::TestingCoverageLoaded(lines) => app.files.testing.set_coverage_lines(&lines),
        FilesMsg::ProfilerRefresh
        | FilesMsg::ProfilerLoaded(_, _, _, _)
        | FilesMsg::ProfilerInstall(_)
        | FilesMsg::ProfilerSelect(_)
        | FilesMsg::ProfilerInstalled(_)
        | FilesMsg::ProfilerCountersStart
        | FilesMsg::ProfilerCountersStarted(_)
        | FilesMsg::ProfilerCountersRead(_)
        | FilesMsg::ProfilerCountersStop
        | FilesMsg::ProfilerRecordStart
        | FilesMsg::ProfilerRecordStop
        | FilesMsg::ProfilerRecordCancel
        | FilesMsg::ProfilerOpenTrace(_)
        | FilesMsg::ProfilerTraceOpened(_)
        | FilesMsg::ProfilerHeapTake
        | FilesMsg::ProfilerHeapDiff(_, _)
        | FilesMsg::ProfilerHeapDiffLoaded(_, _, _)
        | FilesMsg::ProfilerExport(_, _)
        | FilesMsg::ProfilerOperationDone(_) => {}
    }
    Task::none()
}

fn navigation_hover(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(index) = app.files.active else {
        return Task::none();
    };
    let Some(tab) = app.files.tabs.get(index) else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&tab.path) else {
        return Task::none();
    };
    let path = tab.path.clone();
    let text = document.editor.text();
    let offset = document.editor.selections().primary().head;
    navigation_hover_for(app, &folder, &path, &text, offset)
}

fn navigation_hover_at(app: &mut App, path: &str, offset: usize) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get(path) else {
        return Task::none();
    };
    let text = document.editor.text();
    navigation_hover_for(app, &folder, path, &text, offset)
}

fn navigation_hover_for(
    app: &mut App,
    folder: &str,
    path: &str,
    text: &str,
    offset: usize,
) -> Task<Msg> {
    let Some((symbol, line, column)) = nav::identifier_at(text, offset) else {
        app.files.nav_hover = None;
        return Task::none();
    };
    match nav::hover(
        folder,
        path,
        text,
        dawsha_lsp::nav_client::NavPosition { line, column },
    ) {
        Ok(tip) if !tip.display.is_empty() || !tip.documentation.is_empty() => {
            app.files.nav_hover = Some((
                if tip.display.is_empty() {
                    symbol
                } else {
                    tip.display
                },
                tip.documentation,
            ));
        }
        Ok(_) => app.files.nav_hover = None,
        Err(error) => {
            app.files.nav_hover = None;
            app.files.notice = Some(error);
        }
    }
    Task::none()
}

fn navigation_go(app: &mut App, kind: dawsha_lsp::nav_client::NavQuery) -> Task<Msg> {
    use dawsha_lsp::nav_client::NavQuery;
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(index) = app.files.active else {
        return Task::none();
    };
    let Some(tab) = app.files.tabs.get(index) else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&tab.path) else {
        return Task::none();
    };
    let path = tab.path.clone();
    let text = document.editor.text();
    let found = nav::identifier_at(&text, document.editor.selections().primary().head);
    let Some((symbol, line, column)) = found else {
        app.files.notice = Some("Put the cursor on a name first.".to_string());
        return Task::none();
    };
    let result = nav::query(
        &folder,
        &path,
        &text,
        dawsha_lsp::nav_client::NavPosition { line, column },
        kind,
    );
    let title = match kind {
        NavQuery::Definition => format!("Definitions of {symbol}"),
        NavQuery::Implementation => format!("Implementations of {symbol}"),
        NavQuery::References => format!("References to {symbol}"),
    };
    let Ok(locations) = result else {
        app.files.notice = Some(
            result
                .err()
                .unwrap_or_else(|| "Navigation failed.".to_string()),
        );
        return Task::none();
    };
    let outside = locations.iter().any(|location| location.outside);
    let rows: Vec<nav::NavRow> = locations
        .iter()
        .filter_map(|location| {
            let hit = nav::safe_hit(&folder, location)?;
            Some(nav::NavRow {
                label: format!("{}:{}", hit.path, hit.line),
                detail: String::new(),
                hit,
            })
        })
        .collect();
    if kind != NavQuery::References && rows.len() == 1 {
        let hit = &rows[0].hit;
        return open(app, &hit.path, Some(hit.line));
    }
    app.files.nav_panel = Some(nav::NavPanel {
        title,
        note: if rows.is_empty() {
            if outside {
                "Results were outside this project."
            } else {
                "Nothing found."
            }
            .to_string()
        } else if outside {
            "Some results outside this project were omitted.".to_string()
        } else {
            format!("{line}:{column} in {path}")
        },
        rows,
    });
    Task::none()
}

fn navigation_calls(app: &mut App, direction: dawsha_lsp::nav_extras::CallDirection) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let Some(index) = app.files.active else {
        return Task::none();
    };
    let Some(tab) = app.files.tabs.get(index) else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&tab.path) else {
        return Task::none();
    };
    let path = tab.path.clone();
    let text = document.editor.text();
    let Some((symbol, line, column)) =
        nav::identifier_at(&text, document.editor.selections().primary().head)
    else {
        app.files.notice = Some("Put the cursor on a name first.".to_string());
        return Task::none();
    };
    let position = dawsha_lsp::nav_client::NavPosition { line, column };
    let calls = match nav::calls(&folder, &path, &text, position, direction) {
        Ok(calls) => calls,
        Err(error) => {
            app.files.notice = Some(error);
            return Task::none();
        }
    };
    let mut rows = Vec::new();
    for call in calls {
        if let Some(hit) = nav::safe_hit(&folder, &call.symbol) {
            rows.push(nav::NavRow {
                label: call.name.clone(),
                detail: format!("{}:{}", hit.path, hit.line),
                hit,
            });
        }
        for site in call.calls {
            if let Some(hit) = nav::safe_hit(&folder, &site) {
                rows.push(nav::NavRow {
                    label: format!("  {}", call.name),
                    detail: format!("{}:{}", hit.path, hit.line),
                    hit,
                });
            }
        }
    }
    let title = match direction {
        dawsha_lsp::nav_extras::CallDirection::Incoming => format!("Callers of {symbol}"),
        dawsha_lsp::nav_extras::CallDirection::Outgoing => format!("Calls made by {symbol}"),
    };
    let note = if rows.is_empty() {
        "Nothing found.".to_string()
    } else {
        String::new()
    };
    app.files.nav_panel = Some(nav::NavPanel { title, rows, note });
    Task::none()
}

fn start_symbol_rename(state: &mut FilesState) {
    let Some((path, document)) = state
        .active_path()
        .and_then(|path| state.editors.get(path).map(|doc| (path.to_string(), doc)))
    else {
        return;
    };
    let Some((name, _, _)) = nav::identifier_at(
        &document.editor.text(),
        document.editor.selections().primary().head,
    ) else {
        state.notice = Some("Put the cursor on a name first, then press F2.".to_string());
        return;
    };
    state.nav_rename = Some(nav_rename::RenamePreview {
        old_name: name.clone(),
        new_name: name,
        files: None,
        error: Some(format!(
            "Previewing rename in {path} will show every changed file."
        )),
    });
}

fn preview_symbol_rename(state: &mut FilesState) {
    let Some(folder) = state.folder.clone() else {
        return;
    };
    let Some(rename) = state.nav_rename.as_ref() else {
        return;
    };
    let new_name = rename.new_name.trim().to_string();
    let old_name = rename.old_name.clone();
    let Some(index) = state.active else { return };
    let Some(tab) = state.tabs.get(index) else {
        return;
    };
    let Some(document) = state.editors.get(&tab.path) else {
        return;
    };
    let path = tab.path.clone();
    let text = document.editor.text();
    let Some((_, line, column)) =
        nav::identifier_at(&text, document.editor.selections().primary().head)
    else {
        if let Some(rename) = &mut state.nav_rename {
            rename.files = None;
            rename.error =
                Some("Put the cursor on a name before previewing the rename.".to_string());
        }
        return;
    };
    if new_name == old_name || !valid_identifier(&new_name) {
        if let Some(rename) = &mut state.nav_rename {
            rename.error = Some(
                "Enter a different identifier made of letters, digits and underscores.".to_string(),
            );
            rename.files = None;
        }
        return;
    }
    let result = nav::rename(
        &folder,
        &path,
        &text,
        dawsha_lsp::nav_client::NavPosition { line, column },
        &new_name,
    )
    .and_then(|groups| {
        nav_rename::preview_files(&folder, &groups, |project_path| {
            if let Some(document) = state.editors.get(project_path) {
                Ok(document.editor.text())
            } else {
                nav_rename::read_project_file(&folder, project_path)
            }
        })
    });
    if let Some(rename) = &mut state.nav_rename {
        match result {
            Ok(files) => {
                rename.new_name = new_name;
                rename.files = Some(files);
                rename.error = None;
            }
            Err(error) => {
                rename.files = None;
                rename.error = Some(error);
            }
        }
    }
}

fn apply_symbol_rename(state: &mut FilesState) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        return Task::none();
    };
    let Some(files) = state
        .nav_rename
        .as_ref()
        .and_then(|rename| rename.files.clone())
    else {
        return Task::none();
    };
    let mut external = Vec::new();
    for file in &files {
        if let Some(document) = state.editors.get(&file.path) {
            if document.editor.text() != file.original {
                state.notice = Some(
                    "An open file changed after preview. Preview the rename again.".to_string(),
                );
                return Task::none();
            }
            continue;
        }
        let (full, kind) = match dawsha_files::existing_entry(&folder, &file.path) {
            Ok(value) => value,
            Err(error) => {
                state.notice = Some(dawsha_files::describe(error, "Could not apply the rename."));
                return Task::none();
            }
        };
        if kind != dawsha_files::EntryKind::File {
            state.notice = Some("A rename target is not a file.".to_string());
            return Task::none();
        }
        let original_bytes = match std::fs::read(&full) {
            Ok(bytes) => bytes,
            Err(_) => {
                state.notice = Some("Could not read a rename file.".to_string());
                return Task::none();
            }
        };
        let original = match String::from_utf8(original_bytes.clone()) {
            Ok(text) => text,
            Err(_) => {
                state.notice = Some("A rename file is not UTF-8 text.".to_string());
                return Task::none();
            }
        };
        if original != file.original {
            state.notice =
                Some("A file changed after preview. Preview the rename again.".to_string());
            return Task::none();
        }
        let rules = dawsha_files::editor_config(&folder, &file.path);
        external.push((
            full,
            dawsha_files::save_with_rules(&file.text, &original, &rules),
            original_bytes,
        ));
    }
    let mut prepared = Vec::new();
    for file in &files {
        if let Some(document) = state.editors.get(&file.path) {
            let mut editor = document.editor.clone();
            let end = editor.text().chars().count();
            let change = dawsha_editor::Change {
                start: 0,
                end,
                text: file.text.clone(),
            };
            let edit = dawsha_editor::Edit::following(editor.selections(), vec![change]);
            if let Err(error) = editor.apply(edit) {
                state.notice = Some(error.to_string());
                return Task::none();
            }
            prepared.push((file.path.clone(), editor));
        }
    }
    let mut written: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
    for (full, output, original) in external {
        if std::fs::write(&full, output).is_err() {
            let failed_target_restore = std::fs::write(&full, &original).is_err();
            let rollback_failed = written
                .into_iter()
                .fold(failed_target_restore, |failed, (path, previous)| {
                    std::fs::write(path, previous).is_err() || failed
                });
            state.notice = Some(if rollback_failed {
                "The rename failed and a changed file could not be restored.".to_string()
            } else {
                "Could not apply the rename. No files were changed.".to_string()
            });
            return Task::none();
        }
        written.push((full, original));
    }
    for (path, editor) in prepared {
        if let Some(document) = state.editors.get_mut(&path) {
            document.editor = editor;
        }
    }
    state.nav_rename = None;
    state.notice =
        Some("Rename applied. Open files show the edits as unsaved changes.".to_string());
    state.changed.store(true, Ordering::SeqCst);
    Task::none()
}

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first == '$' || first.is_alphabetic())
        && chars
            .all(|character| character == '_' || character == '$' || character.is_alphanumeric())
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

fn testing_coverage(state: &mut FilesState) -> Task<Msg> {
    let service = state.testing.service();
    let Some(folder) = state.folder.clone() else {
        return Task::none();
    };
    let files: Vec<String> = state
        .testing
        .tests
        .iter()
        .filter_map(|test| test.file.clone())
        .collect();
    Task::perform(
        async move {
            let mut lines = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for path in files {
                if seen.insert(path.clone()) {
                    if let Ok(report) = service.coverage(&folder, &path) {
                        lines.extend(report.lines);
                    }
                }
            }
            lines
        },
        |lines| wrap(FilesMsg::TestingCoverageLoaded(lines)),
    )
}

fn profiler_counters_start(state: &mut FilesState) -> Task<Msg> {
    let Some(pid) = state.profiler.selected_pid else {
        state.profiler.message = Some("Pick a process before starting counters.".into());
        return Task::none();
    };
    let service = state.profiler.service();
    state.profiler.message = None;
    Task::perform(async move { service.counters_start(pid) }, |result| {
        wrap(FilesMsg::ProfilerCountersStarted(result))
    })
}

fn profiler_record_start(state: &mut FilesState) -> Task<Msg> {
    let Some(process) = state
        .profiler
        .selected_pid
        .and_then(|pid| {
            state
                .profiler
                .processes
                .iter()
                .find(|process| process.pid == pid)
        })
        .cloned()
    else {
        state.profiler.message = Some("Pick a process before recording a trace.".into());
        return Task::none();
    };
    let service = state.profiler.service();
    state.profiler.busy = true;
    Task::perform(
        async move { service.record_start(process.pid, &process.name) },
        |result| wrap(FilesMsg::ProfilerOperationDone(result)),
    )
}

fn profiler_record_stop(state: &mut FilesState) -> Task<Msg> {
    let service = state.profiler.service();
    state.profiler.busy = true;
    Task::perform(async move { service.record_stop() }, |result| {
        wrap(FilesMsg::ProfilerTraceOpened(result))
    })
}

fn profiler_open_trace(state: &mut FilesState, id: String) -> Task<Msg> {
    let service = state.profiler.service();
    state.profiler.message = Some("Reading trace…".into());
    Task::perform(async move { service.open_trace(&id) }, |result| {
        wrap(FilesMsg::ProfilerTraceOpened(result))
    })
}

fn profiler_heap_take(state: &mut FilesState) -> Task<Msg> {
    let Some(process) = state
        .profiler
        .selected_pid
        .and_then(|pid| {
            state
                .profiler
                .processes
                .iter()
                .find(|process| process.pid == pid)
        })
        .cloned()
    else {
        state.profiler.message = Some("Pick a process before taking a heap snapshot.".into());
        return Task::none();
    };
    let service = state.profiler.service();
    state.profiler.busy = true;
    Task::perform(
        async move { service.heap_take(process.pid, &process.name).map(|_| ()) },
        |result| wrap(FilesMsg::ProfilerOperationDone(result)),
    )
}

fn profiler_heap_diff(state: &mut FilesState, before: String, after: String) -> Task<Msg> {
    let service = state.profiler.service();
    let before_result = before.clone();
    let after_result = after.clone();
    Task::perform(
        async move { service.heap_diff(&before, &after) },
        move |result| {
            wrap(FilesMsg::ProfilerHeapDiffLoaded(
                before_result,
                after_result,
                result,
            ))
        },
    )
}

fn profiler_export(state: &mut FilesState, id: String, hot: bool) -> Task<Msg> {
    let service = state.profiler.service();
    Task::perform(
        async move {
            let (title, file) = if hot {
                ("Export hot paths", format!("{id}.csv"))
            } else {
                ("Export trace", format!("{id}.speedscope.json"))
            };
            let Some(target) = rfd::AsyncFileDialog::new()
                .set_title(title)
                .set_file_name(file)
                .save_file()
                .await
            else {
                return Ok(());
            };
            service.export_to(
                &id,
                if hot {
                    dawsha_profiler::service::ExportKind::Hot
                } else {
                    dawsha_profiler::service::ExportKind::Trace
                },
                target.path(),
            )
        },
        |result| wrap(FilesMsg::ProfilerOperationDone(result)),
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
