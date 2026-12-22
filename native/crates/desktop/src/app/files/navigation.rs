//! Code navigation queries and hover behavior for the Files editor.

use super::explorer::open;
use super::{nav, nav_history};
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState};
use iced::Task;

/// Handles code navigation, hover, rename, and history messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::NavigationDiagnostics(path, diagnostics) => {
            if app.files.tabs.iter().any(|tab| tab.path == path) {
                app.files.set_diagnostics(&path, diagnostics);
            }
        }
        FilesMsg::NavigationState(status) => app.files.language_status = status,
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
        FilesMsg::NavigationGo(kind) => return Some(navigation_go(app, kind)),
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
        record_navigation_origin(&mut app.files);
        return open_navigation(app, &hit.path, hit.line);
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

fn open_navigation(app: &mut App, path: &str, line: usize) -> Task<Msg> {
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
