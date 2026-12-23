//! Stale caller scans for the Files editor, backed by the project language server and bounded file search.

use super::nav;
use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use dawsha_lsp::stale_callers::{
    self, ChangedSymbol, FindKind, Found, Hit, Lookup, StaleOptions, StaleReport, SymbolRef,
    SymbolSource,
};
use dawsha_lsp::types::Language;
use iced::Task;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::time::Duration;

const SYMBOL_TIMEOUT: Duration = Duration::from_millis(800);
const MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024;

struct ServerSymbols {
    folder: String,
}

impl SymbolSource for ServerSymbols {
    fn discover(
        &self,
        path: &str,
        text: &str,
        changed: &BTreeSet<u64>,
        names: &[String],
        limit: usize,
    ) -> Vec<ChangedSymbol> {
        if Language::for_path(path).is_none() {
            return Vec::new();
        }
        let Ok(answer) = nav::service(&self.folder).ask(
            &self.folder,
            path,
            "textDocument/documentSymbol",
            serde_json::json!({}),
            Some(text.to_string()),
            Some(SYMBOL_TIMEOUT),
        ) else {
            return Vec::new();
        };
        let lines: Vec<&str> = text.lines().collect();
        let mut out = Vec::new();
        collect_symbols(&answer.result, &lines, changed, names, limit, &mut out);
        out
    }
}

fn collect_symbols(
    value: &Value,
    lines: &[&str],
    changed: &BTreeSet<u64>,
    names: &[String],
    limit: usize,
    out: &mut Vec<ChangedSymbol>,
) {
    let Some(items) = value.as_array() else {
        return;
    };
    for item in items {
        if out.len() >= limit {
            return;
        }
        if let (Some(name), Some(range)) =
            (item.get("name").and_then(Value::as_str), item.get("range"))
        {
            if is_declaration(item.get("kind").and_then(Value::as_u64)) {
                let start = range
                    .get("start")
                    .and_then(|point| point.get("line"))
                    .and_then(Value::as_u64)
                    .and_then(|line| line.checked_add(1));
                let end = range
                    .get("end")
                    .and_then(|point| point.get("line"))
                    .and_then(Value::as_u64)
                    .and_then(|line| line.checked_add(1));
                let selection = item.get("selectionRange").unwrap_or(range);
                let column = selection
                    .get("start")
                    .and_then(|point| point.get("character"))
                    .and_then(Value::as_u64)
                    .and_then(|column| column.checked_add(1));
                if let (Some(line), Some(end_line), Some(column)) = (start, end, column) {
                    let changed_range = changed.range(line..=end_line).next().is_some();
                    if changed_range || names.iter().any(|previous| previous == name) {
                        if let Ok(index) = usize::try_from(line.saturating_sub(1)) {
                            if let Some(preview) = lines.get(index) {
                                out.push(ChangedSymbol {
                                    name: name.to_string(),
                                    line,
                                    column,
                                    preview: preview.trim().to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
        if let Some(children) = item.get("children") {
            collect_symbols(children, lines, changed, names, limit, out);
        }
    }
}

fn is_declaration(kind: Option<u64>) -> bool {
    matches!(kind, Some(5 | 6 | 9 | 10 | 11 | 12 | 23))
}

struct ServerLookup {
    folder: String,
}

impl Lookup for ServerLookup {
    fn find(
        &self,
        folder: &str,
        symbol: &SymbolRef,
        deleted: bool,
        kind: FindKind,
    ) -> Result<Found, String> {
        if deleted {
            return name_lookup(folder, symbol);
        }
        let resolved = dawsha_workspace::resolve_project_file(folder, &symbol.path)
            .map_err(|error| error.message)?;
        let metadata = fs::metadata(&resolved.full)
            .map_err(|_| "Could not read the changed source file.".to_string())?;
        if metadata.len() > MAX_SOURCE_BYTES {
            return Err("The changed source file is too large to inspect.".to_string());
        }
        let text = fs::read_to_string(&resolved.full)
            .map_err(|_| "Could not read the changed source file as text.".to_string())?;
        let language = Language::for_path(&symbol.path)
            .ok_or_else(|| "This file type has no code navigation service.".to_string())?;
        let method = match kind {
            FindKind::References => "textDocument/references",
            FindKind::Implementations => "textDocument/implementation",
        };
        let mut params = serde_json::json!({
            "position": {
                "line": symbol.line.saturating_sub(1),
                "character": symbol.column.saturating_sub(1)
            }
        });
        if kind == FindKind::References {
            params["context"] = serde_json::json!({ "includeDeclaration": true });
        }
        let answer = nav::service(&self.folder)
            .ask(
                folder,
                &symbol.path,
                method,
                params,
                Some(text),
                Some(SYMBOL_TIMEOUT),
            )
            .map_err(|failure| failure.message)?;
        let hits = dawsha_lsp::nav_extras::locations(&answer.result)
            .into_iter()
            .filter_map(|location| hit_from_location(folder, location))
            .collect();
        Ok(Found {
            hits,
            engine: language.as_str().to_string(),
        })
    }
}

fn hit_from_location(
    folder: &str,
    location: dawsha_lsp::nav_extras::ServerLocation,
) -> Option<Hit> {
    if location.outside || location.line == 0 || location.column == 0 {
        return None;
    }
    let path = nav::project_relative(folder, &location.file)?;
    let resolved = dawsha_workspace::resolve_project_file(folder, &path).ok()?;
    let metadata = fs::metadata(&resolved.full).ok()?;
    if metadata.len() > MAX_SOURCE_BYTES {
        return None;
    }
    let text = fs::read_to_string(&resolved.full).ok()?;
    let line_index = usize::try_from(location.line.saturating_sub(1)).ok()?;
    let preview = text.lines().nth(line_index)?.trim().to_string();
    Some(Hit {
        path,
        line: location.line,
        column: location.column,
        preview,
    })
}

fn name_lookup(folder: &str, symbol: &SymbolRef) -> Result<Found, String> {
    let result = dawsha_files::search_files(
        folder,
        dawsha_files::SearchRequest {
            query: symbol.name.clone(),
            match_case: false,
            whole_word: true,
            regex: false,
            include: String::new(),
        },
    )?;
    let hits = result
        .files
        .into_iter()
        .flat_map(|file| {
            file.matches.into_iter().filter_map(move |matched| {
                Some(Hit {
                    path: file.path.clone(),
                    line: u64::try_from(matched.line).ok()?,
                    column: 1,
                    preview: matched.text,
                })
            })
        })
        .collect();
    Ok(Found {
        hits,
        engine: "name".to_string(),
    })
}

/// Runs Dawsha 1's bounded changed-symbol scan with native language-server and name-search adapters.
pub(super) fn scan(folder: &str) -> Result<StaleReport, String> {
    stale_callers::stale_callers(
        folder,
        &ServerSymbols {
            folder: folder.to_string(),
        },
        &ServerLookup {
            folder: folder.to_string(),
        },
        StaleOptions::default(),
    )
}

/// Handles stale caller window messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::StaleCallersRun => {
            let Some(folder) = app.files.folder.clone() else {
                return Some(Task::none());
            };
            let Ok(id) = nav::next_request_id() else {
                app.files.notice = Some("Code navigation has run out of request ids.".to_string());
                return Some(Task::none());
            };
            app.files.path_menu_open = false;
            app.files.stale_callers_request = Some((id, folder.clone()));
            app.files.stale_callers = None;
            app.files.stale_callers_query.clear();
            let result_folder = folder.clone();
            return Some(crate::work::perform(
                async move { scan(&folder) },
                move |result| Msg::Files(FilesMsg::StaleCallersLoaded(id, result_folder, result)),
            ));
        }
        FilesMsg::StaleCallersLoaded(id, folder, result) => {
            if app.files.stale_callers_request.as_ref() != Some(&(id, folder.clone())) {
                return Some(Task::none());
            }
            app.files.stale_callers_request = None;
            if app.files.folder.as_deref() == Some(&folder) {
                match result {
                    Ok(report) => app.files.stale_callers = Some(report),
                    Err(error) => app.files.notice = Some(error),
                }
            }
        }
        FilesMsg::StaleCallersCancel => {
            app.files.stale_callers_request = None;
            app.files.stale_callers = None;
            app.files.stale_callers_query.clear();
        }
        FilesMsg::StaleCallersSearch(query) => {
            app.files.stale_callers_query = query;
        }
        FilesMsg::StaleCallersOpen(path, line) => {
            let Ok(line) = usize::try_from(line) else {
                return Some(Task::none());
            };
            return Some(super::navigation::open_navigation(app, &path, line));
        }
        _ => return None,
    }
    Some(Task::none())
}
