//! Collects Files editor context away from the window thread before sending it to an agent.

use super::{nav, App};
use crate::app::Msg;
use crate::ask_agent::{ask_code_message, MAX_REFERENCES};
use crate::files_ui::FilesMsg;
use dawsha_files::{search_files, SearchRequest};
use dawsha_lsp::nav_client::{NavPosition, NavQuery};
use iced::Task;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

/// The wait used by Dawsha 1 before it falls back to searching references by name.
const REFERENCES_WAIT: Duration = Duration::from_secs(4);

/// Starts collecting the active code selection and references on a worker thread.
pub(super) fn ask_agent(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        app.files.notice = Some("Open a project before asking an agent about code.".to_string());
        return Task::none();
    };
    let Some(path) = app.files.active_path().map(str::to_string) else {
        app.files.notice = Some("Open a source file first.".to_string());
        return Task::none();
    };
    let Some(document) = app.files.editors.get(&path) else {
        app.files.notice = Some("Wait for the source file to finish opening.".to_string());
        return Task::none();
    };
    let text = document.editor.text();
    let selection = document.editor.selections().primary();
    let buffer = document.editor.buffer();
    let start = buffer.position_of(selection.start());
    let end = buffer.position_of(selection.end());
    let cursor = selection.head;
    let code = if selection.is_empty() {
        buffer
            .line(buffer.position_of(cursor).line)
            .unwrap_or_default()
    } else {
        buffer.slice(selection.start(), selection.end())
    };
    app.files.ask_agent_run = app.files.ask_agent_run.saturating_add(1);
    let run = app.files.ask_agent_run;
    app.files.notice = Some("Collecting where this is used…".to_string());
    crate::work::perform(
        async move {
            let work_folder = folder.clone();
            let work_path = path.clone();
            let result = std::thread::Builder::new()
                .name("ask-agent-collect".to_string())
                .spawn(move || {
                    collect(
                        &work_folder,
                        &work_path,
                        &text,
                        cursor,
                        start.line.saturating_add(1),
                        end.line.saturating_add(1),
                        code,
                    )
                });
            let prompt = match result {
                Ok(worker) => match worker.join() {
                    Ok(prompt) => prompt,
                    Err(_) => {
                        Err("Could not collect code context for the agent question.".to_string())
                    }
                },
                Err(error) => Err(format!("Could not start code context collection: {error}")),
            };
            (run, folder, path, prompt)
        },
        |(run, folder, path, result)| Msg::Files(FilesMsg::AskAgentDone(run, folder, path, result)),
    )
}

fn collect(
    folder: &str,
    path: &str,
    text: &str,
    cursor: usize,
    start_line: usize,
    end_line: usize,
    code: String,
) -> Result<String, String> {
    let found = nav::identifier_at(text, cursor);
    let (symbol, references, by_name) = if let Some((symbol, line, column)) = found.as_ref() {
        match reference_locations(
            folder,
            path,
            text,
            NavPosition {
                line: *line,
                column: *column,
            },
        ) {
            Some(locations) if !locations.is_empty() => {
                let hits = locations
                    .iter()
                    .filter_map(|location| nav::safe_hit(folder, location))
                    .take(MAX_REFERENCES + 1)
                    .map(|hit| {
                        let preview = preview(folder, &hit.path, hit.line);
                        (hit.path, hit.line, preview)
                    })
                    .collect::<Vec<_>>();
                (Some(symbol.clone()), hits, false)
            }
            // A failed search must not lose the question: it goes without references.
            _ => (
                Some(symbol.clone()),
                name_references(folder, symbol).unwrap_or_default(),
                true,
            ),
        }
    } else {
        (None, Vec::new(), false)
    };
    Ok(ask_code_message(
        path,
        start_line,
        end_line,
        symbol.as_deref(),
        &code,
        &references
            .iter()
            .map(|(path, line, preview)| (path.as_str(), *line, preview.as_str()))
            .collect::<Vec<_>>(),
        by_name,
    ))
}

fn reference_locations(
    folder: &str,
    path: &str,
    text: &str,
    position: NavPosition,
) -> Option<Vec<dawsha_lsp::nav_extras::ServerLocation>> {
    let folder = folder.to_string();
    let path = path.to_string();
    let text = text.to_string();
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("ask-agent-references".to_string())
        .spawn(move || {
            let result = nav::query(&folder, &path, &text, position, NavQuery::References);
            let _ = sender.send(result);
        })
        .ok()?;
    receiver.recv_timeout(REFERENCES_WAIT).ok()?.ok()
}

fn name_references(folder: &str, symbol: &str) -> Result<Vec<(String, usize, String)>, String> {
    search_files(
        folder,
        SearchRequest {
            query: symbol.to_string(),
            match_case: true,
            whole_word: true,
            regex: false,
            include: String::new(),
        },
    )
    .map(|result| {
        result
            .files
            .into_iter()
            .flat_map(|file| {
                file.matches
                    .into_iter()
                    .map(move |item| (file.path.clone(), item.line, item.text))
            })
            .take(MAX_REFERENCES + 1)
            .collect()
    })
    .map_err(|error| format!("Could not search project references: {error}"))
}

fn preview(folder: &str, relative: &str, line: usize) -> String {
    let root = Path::new(folder).canonicalize().ok();
    let candidate = root.as_ref().map(|root| root.join(relative));
    let Some((root, candidate)) = root.zip(candidate) else {
        return String::new();
    };
    let Ok(resolved) = candidate.canonicalize() else {
        return String::new();
    };
    if !resolved.starts_with(root) {
        return String::new();
    }
    std::fs::read_to_string(resolved)
        .ok()
        .and_then(|contents| {
            contents
                .lines()
                .nth(line.saturating_sub(1))
                .map(str::to_string)
        })
        .unwrap_or_default()
}
