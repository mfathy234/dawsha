//! Code navigation queries and hover behavior for the Files editor.

use super::explorer::open;
use super::{nav, nav_history};
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState};
use iced::Task;

/// Returns an open TypeScript document for the requested project, if one exists.
pub fn open_typescript_path(files: &FilesState, folder: &str) -> Option<String> {
    let state = if files.shows_folder(Some(folder)) {
        files
    } else {
        files.hidden_state(folder)?
    };
    state
        .tabs
        .iter()
        .find(|tab| {
            state.editors.contains_key(&tab.path)
                && std::path::Path::new(&tab.path)
                    .extension()
                    .is_some_and(|extension| {
                        extension.eq_ignore_ascii_case("ts")
                            || extension.eq_ignore_ascii_case("tsx")
                    })
        })
        .map(|tab| tab.path.clone())
}

/// Handles code navigation, hover, rename, and history messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::NavigationDiagnostics(path, diagnostics) => {
            if app.files.tabs.iter().any(|tab| tab.path == path) {
                app.files.set_diagnostics(&path, diagnostics);
            }
        }
        FilesMsg::NavigationState(status, can_install) => {
            app.files.language_status = status;
            app.files.language_can_install = can_install;
        }
        FilesMsg::OutlineRefresh => return Some(outline_refresh(app)),
        FilesMsg::OutlineLoaded(path, run, result) => {
            if app.files.outline_request.as_ref() != Some(&(path.clone(), run))
                || app.files.active_path() != Some(path.as_str())
            {
                return Some(Task::none());
            }
            app.files.outline_loading = false;
            // Without a server, or with nothing from it, what was read from the text stays.
            if let Ok(symbols) = result {
                if !symbols.is_empty() {
                    app.files.outline_symbols = symbols;
                }
            }
            app.files.outline_error = None;
        }
        FilesMsg::OutlineOpen(path, line) => return Some(open_navigation(app, &path, line)),
        FilesMsg::NavigationRestart(folder, path) => {
            if app.files.folder.as_deref() != Some(&folder)
                || app.files.active_path() != Some(path.as_str())
            {
                return Some(Task::none());
            }
            let Ok(id) = nav::next_request_id() else {
                app.files.notice = Some("Code navigation has run out of request ids.".to_string());
                return Some(Task::none());
            };
            app.files.language_restart = Some((id, folder.clone(), path.clone()));
            let target_folder = folder.clone();
            let target_path = path.clone();
            return Some(Task::perform(
                async move {
                    nav::service(&target_folder)
                        .restart(&target_folder, &target_path)
                        .map(|_| ())
                        .ok_or_else(|| "The language server could not be restarted.".to_string())
                },
                move |result| Msg::Files(FilesMsg::NavigationRestarted(id, folder, path, result)),
            ));
        }
        FilesMsg::NavigationRestarted(id, folder, path, result) => {
            if app.files.language_restart.as_ref() == Some(&(id, folder.clone(), path.clone())) {
                app.files.language_restart = None;
                if let Err(error) = result {
                    if app.files.folder.as_deref() == Some(&folder)
                        && app.files.active_path() == Some(path.as_str())
                    {
                        app.files.notice = Some(error);
                    }
                }
            }
        }
        FilesMsg::NavigationInstall(folder) => {
            if app.files.folder.as_deref() != Some(&folder)
                || !app.files.language_can_install
                || app.files.language_install.is_some()
            {
                return Some(Task::none());
            }
            let Ok(id) = nav::next_request_id() else {
                app.files.notice = Some("Code navigation has run out of request ids.".to_string());
                return Some(Task::none());
            };
            app.files.language_install = Some((id, folder.clone()));
            let target = folder.clone();
            return Some(Task::perform(
                async move {
                    match nav::service(&target).install_csharp() {
                        dawsha_lsp::csharp::InstallResult::Ok => Ok(()),
                        dawsha_lsp::csharp::InstallResult::Failed(error) => Err(error),
                    }
                },
                move |result| Msg::Files(FilesMsg::NavigationInstalled(id, folder, result)),
            ));
        }
        FilesMsg::NavigationInstalled(id, folder, result) => {
            if app.files.language_install.as_ref() == Some(&(id, folder.clone())) {
                app.files.language_install = None;
                if app.files.folder.as_deref() == Some(&folder) {
                    if let Err(error) = result {
                        app.files.notice = Some(error);
                    }
                }
            }
        }
        FilesMsg::NavigationWorkspaceTypescriptRead(folder) => {
            if app.files.folder.as_deref() != Some(&folder)
                || app.files.workspace_typescript_checked.as_deref() == Some(&folder)
                || app.files.workspace_typescript_read_pending.as_deref() == Some(&folder)
            {
                return Some(Task::none());
            }
            app.files.workspace_typescript_read_pending = Some(folder.clone());
            let target = folder.clone();
            return Some(Task::perform(
                async move { nav::workspace_typescript_status(std::path::Path::new(&target)) },
                move |result| {
                    Msg::Files(FilesMsg::NavigationWorkspaceTypescriptLoaded(
                        folder, result,
                    ))
                },
            ));
        }
        FilesMsg::NavigationWorkspaceTypescriptLoaded(folder, result) => {
            if app.files.workspace_typescript_read_pending.as_deref() == Some(&folder) {
                app.files.workspace_typescript_read_pending = None;
            }
            if app.files.folder.as_deref() == Some(&folder) {
                app.files.workspace_typescript_checked = Some(folder);
                match result {
                    Ok(status) => app.files.workspace_typescript = status,
                    Err(error) => app.files.notice = Some(error),
                }
            }
        }
        FilesMsg::NavigationWorkspaceTypescriptPrompt(open) => {
            app.files.workspace_typescript_prompt =
                if open { app.files.folder.clone() } else { None };
        }
        FilesMsg::NavigationWorkspaceTypescriptChoose(folder, approve) => {
            if app.files.workspace_typescript_action.is_some() {
                return Some(Task::none());
            }
            let Ok(id) = nav::next_request_id() else {
                app.files.notice = Some("Code navigation has run out of request ids.".to_string());
                return Some(Task::none());
            };
            app.files.workspace_typescript_action = Some((id, folder.clone(), approve));
            nav::mark_workspace_typescript_choice(id);
            let target = folder.clone();
            let open_path = open_typescript_path(&app.files, &folder);
            return Some(Task::perform(
                async move {
                    let result = nav::choose_workspace_typescript_request(
                        std::path::Path::new(&target),
                        approve,
                        id,
                    )?;
                    let mut restart_error = None;
                    if approve && result.is_some() {
                        if let Some(path) = open_path {
                            if nav::service(&target).restart(&target, &path).is_none() {
                                restart_error = Some("The approval was saved, but the TypeScript server could not be restarted.".to_string());
                            }
                        }
                    }
                    Ok((result, restart_error))
                },
                move |result| {
                    Msg::Files(FilesMsg::NavigationWorkspaceTypescriptChanged(
                        id, folder, result,
                    ))
                },
            ));
        }
        FilesMsg::NavigationWorkspaceTypescriptChanged(id, folder, result) => {
            let current = app.files.workspace_typescript_action.as_ref().is_some_and(
                |(current_id, current_folder, _)| *current_id == id && current_folder == &folder,
            );
            if current {
                app.files.workspace_typescript_action = None;
                app.files.workspace_typescript_prompt = None;
            }
            if current && app.files.folder.as_deref() == Some(&folder) {
                match result {
                    Ok((status, restart_error)) => {
                        app.files.workspace_typescript = status;
                        if let Some(error) = restart_error {
                            app.files.notice = Some(error);
                        }
                    }
                    Err(error) => app.files.notice = Some(error),
                }
            }
        }
        FilesMsg::NavigationGo(kind) => return Some(navigation_go(app, kind)),
        FilesMsg::NavigationGoLoaded(id, folder, path, result) => {
            if app.files.nav_request_id != Some(id) {
                return Some(Task::none());
            }
            app.files.nav_request_id = None;
            app.files.nav_lookup_visible = false;
            app.files.nav_lookup_started = None;
            let submitted_text = app.files.nav_request_text.take();
            if app.files.folder.as_deref() != Some(&folder)
                || app.files.active_path() != Some(path.as_str())
                || app
                    .files
                    .editors
                    .get(&path)
                    .is_none_or(|document| Some(document.editor.text()) != submitted_text)
            {
                return Some(Task::none());
            }
            match result {
                Ok((Some(hit), _)) => {
                    record_navigation_origin(&mut app.files);
                    return Some(open_navigation(app, &hit.path, hit.line));
                }
                Ok((None, panel)) => app.files.nav_panel = Some(panel),
                Err(error) => app.files.notice = Some(error),
            }
        }
        FilesMsg::NavigationCancel => {
            if let (Some(id), Some(folder)) =
                (app.files.nav_request_id.take(), app.files.folder.as_ref())
            {
                nav::service(folder).cancel(id);
            }
            app.files.nav_request_text = None;
            app.files.nav_panel = None;
            app.files.nav_lookup_visible = false;
            app.files.nav_lookup_started = None;
        }
        FilesMsg::NavigationCalls(direction) => return Some(navigation_calls(app, direction)),
        FilesMsg::NavigationHover => return Some(navigation_hover(app)),
        FilesMsg::NavigationHoverAt(path, offset) => {
            return Some(navigation_hover_at(app, &path, offset))
        }
        FilesMsg::NavigationOpen(path, line) => {
            record_navigation_origin(&mut app.files);
            return Some(open_navigation(app, &path, line));
        }
        FilesMsg::NavigationBack => return Some(navigation_history_step(app, false)),
        FilesMsg::NavigationForward => return Some(navigation_history_step(app, true)),
        FilesMsg::NavigationDismiss => {
            app.files.nav_panel = None;
            app.files.nav_hover = None;
        }
        FilesMsg::NavigationRenameStart => super::rename_ops::start_symbol_rename(&mut app.files),
        FilesMsg::NavigationRenameName(name) => {
            if let Some(rename) = &mut app.files.nav_rename {
                rename.new_name = name;
                rename.files = None;
            }
        }
        FilesMsg::NavigationRenamePreview => {
            super::rename_ops::preview_symbol_rename(&mut app.files)
        }
        FilesMsg::NavigationRenameApply => {
            return Some(super::rename_ops::apply_symbol_rename(&mut app.files))
        }
        FilesMsg::NavigationRenameCancel => app.files.nav_rename = None,
        _ => return None,
    }
    Some(Task::none())
}

/// Requests document symbols for the active editor, ignoring answers after the active file changes.
pub(super) fn outline_refresh(app: &mut App) -> Task<Msg> {
    app.files.outline_request_number = app.files.outline_request_number.saturating_add(1);
    let run = app.files.outline_request_number;
    let Some(folder) = app.files.folder.clone() else {
        app.files.outline_request = None;
        app.files.outline_symbols.clear();
        app.files.outline_loading = false;
        return Task::none();
    };
    let Some(path) = app.files.active_path().map(str::to_string) else {
        app.files.outline_request = None;
        app.files.outline_symbols.clear();
        app.files.outline_loading = false;
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&path) else {
        app.files.outline_request = None;
        app.files.outline_symbols.clear();
        app.files.outline_loading = false;
        return Task::none();
    };
    app.files.outline_symbols = crate::outline::local_outline(&path, &document.editor.text());
    app.files.outline_request = Some((path.clone(), run));
    app.files.outline_loading = app.files.outline_symbols.is_empty();
    app.files.outline_error = None;
    let result_path = path.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || nav::outline_symbols(&folder, &path))
                .await
                .map_err(|_| {
                    "The language service could not finish the outline request.".to_string()
                })?
        },
        move |result| Msg::Files(FilesMsg::OutlineLoaded(result_path, run, result)),
    )
}

pub(super) fn navigation_hover(app: &mut App) -> Task<Msg> {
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

pub(super) fn navigation_hover_at(app: &mut App, path: &str, offset: usize) -> Task<Msg> {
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

pub(super) fn navigation_go(app: &mut App, kind: dawsha_lsp::nav_client::NavQuery) -> Task<Msg> {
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
    if let Some(previous) = app.files.nav_request_id {
        nav::service(&folder).cancel(previous);
    }
    let Ok(id) = nav::next_request_id() else {
        app.files.notice = Some("Code navigation has run out of request ids.".to_string());
        return Task::none();
    };
    app.files.nav_request_id = Some(id);
    app.files.nav_lookup_visible = false;
    app.files.nav_lookup_started = Some(std::time::Instant::now());
    app.files.nav_request_text = Some(text.clone());
    app.files.nav_panel = None;
    let request_folder = folder.clone();
    let request_path = path.clone();
    Task::perform(
        async move {
            let locations = nav::query_cancellable(
                &request_folder,
                &request_path,
                &text,
                dawsha_lsp::nav_client::NavPosition { line, column },
                kind,
                id,
            )?;
            let outside = locations.iter().any(|location| location.outside);
            let rows: Vec<nav::NavRow> = locations
                .iter()
                .filter_map(|location| {
                    let hit = nav::safe_hit(&request_folder, location)?;
                    Some(nav::NavRow {
                        label: format!("{}:{}", hit.path, hit.line),
                        detail: String::new(),
                        hit,
                    })
                })
                .collect();
            let title = match kind {
                NavQuery::Definition => format!("Definitions of {symbol}"),
                NavQuery::Implementation => format!("Implementations of {symbol}"),
                NavQuery::References => format!("References to {symbol}"),
            };
            let direct = (kind != NavQuery::References && rows.len() == 1)
                .then(|| rows.first().map(|row| row.hit.clone()))
                .flatten();
            let note = if rows.is_empty() {
                if outside {
                    "Results were outside this project."
                } else {
                    "Nothing found."
                }
                .to_string()
            } else if outside {
                "Some results outside this project were omitted.".to_string()
            } else {
                format!("{line}:{column} in {request_path}")
            };
            Ok((direct, nav::NavPanel { title, note, rows }))
        },
        move |result| Msg::Files(FilesMsg::NavigationGoLoaded(id, folder, path, result)),
    )
}

pub(super) fn record_navigation_origin(state: &mut FilesState) {
    let Some(index) = state.active else {
        return;
    };
    let Some(tab) = state.tabs.get(index) else {
        return;
    };
    let Some(document) = state.editors.get(&tab.path) else {
        return;
    };
    state.nav_history.record(nav_history::Point::new(
        tab.path.clone(),
        document.editor.selections().primary().head,
    ));
}

pub(super) fn open_navigation(app: &mut App, path: &str, line: usize) -> Task<Msg> {
    let task = open(app, path, Some(line));
    if let Some(index) = app.files.tabs.iter().position(|tab| tab.path == path) {
        if let Some(document) = app.files.editors.get_mut(path) {
            let offset = document.editor.buffer().offset_of(dawsha_editor::Position {
                line: line.saturating_sub(1),
                column: 0,
            });
            document
                .editor
                .set_selections(dawsha_editor::Selections::at(offset));
            return super::editor_tabs::scroll_to_line(&app.files, index);
        }
    }
    task
}

pub(super) fn navigation_history_step(app: &mut App, forward: bool) -> Task<Msg> {
    let Some(index) = app.files.active else {
        return Task::none();
    };
    let Some(tab) = app.files.tabs.get(index) else {
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&tab.path) else {
        return Task::none();
    };
    let current = nav_history::Point::new(
        tab.path.clone(),
        document.editor.selections().primary().head,
    );
    let target = if forward {
        app.files.nav_history.forward(current)
    } else {
        app.files.nav_history.back(current)
    };
    let Some(target) = target else {
        return Task::none();
    };
    let Some(target_index) = app
        .files
        .tabs
        .iter()
        .position(|tab| tab.path == target.path)
    else {
        app.files.nav_history.forget(&target.path);
        return Task::none();
    };
    app.files.active = Some(target_index);
    if let Some(document) = app.files.editors.get_mut(&target.path) {
        let offset = target.offset.min(document.editor.text().chars().count());
        document
            .editor
            .set_selections(dawsha_editor::Selections::at(offset));
        let position = document.editor.buffer().position_of(offset);
        app.files.tabs[target_index].line = Some(position.line.saturating_add(1));
    }
    app.files.previews.choice.insert(target.path.clone(), false);
    app.files.editor_focus = true;
    super::editor_tabs::scroll_to_line(&app.files, target_index)
}

pub(super) fn navigation_calls(
    app: &mut App,
    direction: dawsha_lsp::nav_extras::CallDirection,
) -> Task<Msg> {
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
