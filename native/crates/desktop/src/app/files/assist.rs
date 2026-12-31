//! Completion, signature help, quick fixes and format document through the language service. Every answer carries
//! the text it was asked about and is dropped once that text or the caret has changed.

use super::assist_lsp::{self as lsp, Action, Item, Signature, TextChange};
use super::editor::{active_document_for_reading, EditorDocument};
use super::{nav, nav_rename};
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState};
use dawsha_editor::{Change, Edit, Selections};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::Task;
use serde_json::{json, Value};

/// What a request was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub id: u64,
    pub folder: String,
    pub path: String,
    pub buffer: (u64, u64),
    pub caret: usize,
    /// Asked for by the person, so a failure is said.
    pub asked: bool,
}

#[derive(Debug, Clone)]
pub struct Completion {
    pub ticket: Ticket,
    /// Where the word being completed starts.
    pub start: usize,
    pub items: Vec<Item>,
    pub shown: Vec<usize>,
    pub selected: usize,
    pub incomplete: bool,
}

#[derive(Debug, Clone)]
pub struct Fixes {
    pub ticket: Ticket,
    pub list: Vec<Action>,
    pub selected: usize,
}

#[derive(Debug, Default)]
pub struct Assist {
    pub completion: Option<Completion>,
    pub signature: Option<(Ticket, Signature)>,
    pub fixes: Option<Fixes>,
    completion_wait: Option<u64>,
    signature_wait: Option<u64>,
    fixes_wait: Option<u64>,
    format_wait: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum AssistMsg {
    Complete,
    QuickFix,
    Format,
    SignatureHelp,
    Close,
    Pick(usize),
    Choose(usize),
    Completed(Ticket, Result<Value, String>),
    Signed(Ticket, Result<Value, String>),
    Offered(Ticket, Result<Value, String>),
    Formatted(Ticket, Result<Value, String>),
    Resolved(Ticket, Result<Value, String>),
    ActionResolved(Ticket, Action, Result<Value, String>),
    Ran(Result<Value, String>),
}

fn wrap(message: AssistMsg) -> Msg {
    Msg::Files(FilesMsg::Editor(super::editor_actions::EditorMsg::Assist(
        message,
    )))
}

fn key_of(document: &EditorDocument) -> (u64, u64) {
    let buffer = document.editor.buffer();
    (buffer.id(), buffer.revision())
}

fn head(document: &EditorDocument) -> usize {
    document.editor.selections().primary().head
}

fn active(state: &FilesState) -> Option<&EditorDocument> {
    state.active_path().and_then(|path| state.editors.get(path))
}

/// Whether the text and the caret are still the ones the answer was asked for.
fn current(state: &FilesState, ticket: &Ticket) -> bool {
    state.folder.as_deref() == Some(ticket.folder.as_str())
        && state.active_path() == Some(ticket.path.as_str())
        && active(state).is_some_and(|document| {
            key_of(document) == ticket.buffer && head(document) == ticket.caret
        })
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn word_start(document: &EditorDocument, caret: usize) -> usize {
    let buffer = document.editor.buffer();
    let line = buffer.position_of(caret).line;
    let from = buffer.line_start(line).unwrap_or(0);
    let before = buffer.slice(from, caret);
    caret - before.chars().rev().take_while(|&c| is_word(c)).count()
}

/// The ticket of a request, when the language service holds the active document.
fn ticket(app: &mut App, asked: bool) -> Option<Ticket> {
    let folder = app.files.folder.clone()?;
    let path = app.files.active_path()?.to_string();
    let document = app.files.editors.get(&path)?;
    if document.read_only || dawsha_lsp::types::Language::for_path(&path).is_none() {
        if asked {
            app.files.notice = Some("No language server serves this file.".to_string());
        }
        return None;
    }
    let (buffer, caret) = (key_of(document), head(document));
    // A document the service never opened has no server behind it; asking would start one.
    if !app.files.navigation_text.contains_key(&path) {
        return None;
    }
    super::sync_navigation(&mut app.files);
    Some(Ticket {
        id: nav::next_request_id().ok()?,
        folder,
        path,
        buffer,
        caret,
        asked,
    })
}

fn request(
    ticket: Ticket,
    method: &'static str,
    params: Value,
    done: fn(Ticket, Result<Value, String>) -> AssistMsg,
) -> Task<Msg> {
    let asked = ticket.clone();
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                nav::service(&asked.folder)
                    .request(&asked.folder, &asked.path, method, params, asked.id)
                    .map(|answer| answer.result)
                    .map_err(|failure| failure.message)
            })
            .await
            .map_err(|_| "The language service could not finish the request.".to_string())?
        },
        move |result| wrap(done(ticket.clone(), result)),
    )
}

fn cancel(folder: Option<&str>, id: Option<u64>) {
    if let (Some(folder), Some(id)) = (folder, id) {
        nav::service(folder).cancel(id);
    }
}

fn here(app: &App, ticket: &Ticket) -> Value {
    active(&app.files).map_or(Value::Null, |document| {
        lsp::position(document.editor.buffer(), ticket.caret)
    })
}

fn ask_completion(app: &mut App, trigger: Option<char>, asked: bool) -> Task<Msg> {
    let Some(ticket) = ticket(app, asked) else {
        return Task::none();
    };
    let assist = &mut app.files.editor_ui.assist;
    cancel(app.files.folder.as_deref(), assist.completion_wait);
    assist.completion_wait = Some(ticket.id);
    let context = match trigger {
        Some(c) => json!({ "triggerKind": 2, "triggerCharacter": c.to_string() }),
        None => json!({ "triggerKind": 1 }),
    };
    let params = json!({ "position": here(app, &ticket), "context": context });
    request(
        ticket,
        "textDocument/completion",
        params,
        AssistMsg::Completed,
    )
}

fn ask_signature(app: &mut App, asked: bool) -> Task<Msg> {
    let Some(ticket) = ticket(app, asked) else {
        return Task::none();
    };
    app.files.editor_ui.assist.signature_wait = Some(ticket.id);
    let params = json!({ "position": here(app, &ticket) });
    request(
        ticket,
        "textDocument/signatureHelp",
        params,
        AssistMsg::Signed,
    )
}

fn ask_fixes(app: &mut App) -> Task<Msg> {
    let Some(ticket) = ticket(app, true) else {
        return Task::none();
    };
    let Some(document) = active(&app.files) else {
        return Task::none();
    };
    let buffer = document.editor.buffer();
    let selection = document.editor.selections().primary();
    let range = json!({
        "start": lsp::position(buffer, selection.start()),
        "end": lsp::position(buffer, selection.end()),
    });
    let line = buffer.position_of(selection.head).line;
    let diagnostics: Vec<Value> = nav::raw_diagnostics(&ticket.folder, &ticket.path)
        .into_iter()
        .filter(|held| {
            lsp::range(held.get("range").unwrap_or(&Value::Null))
                .is_some_and(|((from, _), (to, _))| from <= line && line <= to)
        })
        .collect();
    app.files.editor_ui.assist.fixes_wait = Some(ticket.id);
    let params =
        json!({ "range": range, "context": { "diagnostics": diagnostics, "triggerKind": 1 } });
    request(
        ticket,
        "textDocument/codeAction",
        params,
        AssistMsg::Offered,
    )
}

fn ask_format(app: &mut App) -> Task<Msg> {
    let Some(ticket) = ticket(app, true) else {
        return Task::none();
    };
    let Some(document) = active(&app.files) else {
        return Task::none();
    };
    let rules = &document.indent_rules;
    let options =
        json!({ "tabSize": rules.tab_size, "insertSpaces": !rules.unit.starts_with('\t') });
    app.files.editor_ui.assist.format_wait = Some(ticket.id);
    request(
        ticket,
        "textDocument/formatting",
        json!({ "options": options }),
        AssistMsg::Formatted,
    )
}

/// Closes every popup and forgets the answers still coming.
pub fn close(state: &mut FilesState) {
    let assist = &mut state.editor_ui.assist;
    cancel(state.folder.as_deref(), assist.completion_wait.take());
    *assist = Assist::default();
}

fn apply_changes(state: &mut FilesState, changes: Vec<Change>) {
    let Some(document) = active_document_for_reading(state) else {
        return;
    };
    let edit = Edit::following(document.editor.selections(), changes);
    if let Err(error) = document.editor.apply(edit) {
        state.notice = Some(error.to_string());
    }
}

/// Puts the chosen item in the text as one undoable step.
pub fn accept(app: &mut App, index: usize) -> Task<Msg> {
    let Some(list) = app.files.editor_ui.assist.completion.take() else {
        return Task::none();
    };
    let Some(item) = list.shown.get(index).map(|&at| list.items[at].clone()) else {
        return Task::none();
    };
    if !current(&app.files, &list.ticket) {
        return Task::none();
    }
    let Some(document) = active_document_for_reading(&mut app.files) else {
        return Task::none();
    };
    let caret = head(document);
    let buffer = document.editor.buffer();
    let (start, end) = item
        .range
        .and_then(|range| {
            let held = lsp::changes(
                buffer,
                &[TextChange {
                    range,
                    text: String::new(),
                }],
            )?;
            held.first()
                .map(|change| (change.start, change.end.max(caret)))
        })
        .unwrap_or((list.start, caret));
    let (text, stop) = if item.snippet {
        lsp::plain_snippet(&item.insert)
    } else {
        (item.insert.clone(), None)
    };
    let inside = stop.unwrap_or_else(|| text.chars().count());
    let mut changes = lsp::changes(buffer, &item.additional).unwrap_or_default();
    changes.retain(|change| change.end <= start);
    let after = dawsha_editor::edit::map_offset(start, &changes) + inside;
    changes.push(Change { start, end, text });
    let first_line = buffer.position_of(start).line;
    let edit = Edit::with_selections(changes, Selections::at(after));
    if let Err(error) = document.editor.apply(edit) {
        app.files.notice = Some(error.to_string());
        return Task::none();
    }
    if !item.additional.is_empty() || item.raw.get("data").is_none() {
        return Task::none();
    }
    let Some(mut ticket) = ticket(app, false) else {
        return Task::none();
    };
    // For a resolve answer the caret holds where the inserted line starts: only edits above it are taken.
    ticket.caret = active(&app.files)
        .and_then(|document| document.editor.buffer().line_start(first_line))
        .unwrap_or(0);
    request(
        ticket,
        "completionItem/resolve",
        item.raw,
        AssistMsg::Resolved,
    )
}

/// Adds the lines a resolved item needs elsewhere in the file, such as its import.
fn resolved(app: &mut App, ticket: &Ticket, item: &Value) {
    let unchanged = app.files.active_path() == Some(ticket.path.as_str())
        && active(&app.files).is_some_and(|document| key_of(document) == ticket.buffer);
    let edits = lsp::text_changes(item.get("additionalTextEdits"));
    if !unchanged || edits.is_empty() {
        return;
    }
    let Some(document) = active(&app.files) else {
        return;
    };
    let mut changes = lsp::changes(document.editor.buffer(), &edits).unwrap_or_default();
    changes.retain(|change| change.end <= ticket.caret);
    apply_changes(&mut app.files, changes);
}

/// Applies a server's workspace edit: straight to the open file, or through the preview when it touches others.
fn apply_workspace_edit(app: &mut App, ticket: &Ticket, title: &str, edit: &Value) {
    let result = dawsha_lsp::nav_extras::rename(edit).and_then(|groups| {
        nav_rename::preview_files(&ticket.folder, &groups, |path| {
            match app.files.editors.get(path) {
                Some(document) => Ok(document.editor.text()),
                None => nav_rename::read_project_file(&ticket.folder, path),
            }
        })
        .map(|files| (groups, files))
    });
    let (groups, files) = match result {
        Ok(found) => found,
        Err(error) => {
            app.files.notice = Some(error);
            return;
        }
    };
    if files.len() == 1 && files[0].path == ticket.path {
        let edits: Vec<TextChange> = groups[0]
            .edits
            .iter()
            .map(|edit| {
                let at = |value: u64| usize::try_from(value.saturating_sub(1)).unwrap_or(0);
                TextChange {
                    range: (
                        (at(edit.line), at(edit.column)),
                        (at(edit.end_line), at(edit.end_column)),
                    ),
                    text: edit.new_text.clone(),
                }
            })
            .collect();
        if let Some(document) = active(&app.files) {
            match lsp::changes(document.editor.buffer(), &edits) {
                Some(changes) => apply_changes(&mut app.files, changes),
                None => app.files.notice = Some("The edits overlap; nothing changed.".into()),
            }
        }
    } else if !files.is_empty() {
        app.files.nav_rename = Some(nav_rename::RenamePreview {
            title: Some(title.to_string()),
            old_name: String::new(),
            new_name: String::new(),
            files: Some(files),
            error: None,
        });
    }
}

/// Runs a chosen quick fix: its edit, else what resolving it gives, else its command.
fn run_action(app: &mut App, ticket: Ticket, action: Action, resolve: bool) -> Task<Msg> {
    if !current(&app.files, &ticket) {
        app.files.notice = Some("The text changed. Ask for quick fixes again.".to_string());
        return Task::none();
    }
    let command = action
        .raw
        .get("command")
        .filter(|value| value.is_object())
        .or_else(|| action.raw.get("command").is_some().then_some(&action.raw))
        .cloned();
    if let Some(edit) = action.raw.get("edit") {
        apply_workspace_edit(app, &ticket, &action.title, edit);
    } else if resolve && action.raw.get("data").is_some() {
        let asked = ticket.clone();
        let raw = action.raw.clone();
        return crate::work::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    nav::service(&asked.folder)
                        .request(
                            &asked.folder,
                            &asked.path,
                            "codeAction/resolve",
                            raw,
                            asked.id,
                        )
                        .map(|answer| answer.result)
                        .map_err(|failure| failure.message)
                })
                .await
                .map_err(|_| "The language service could not finish the request.".to_string())?
            },
            move |result| {
                wrap(AssistMsg::ActionResolved(
                    ticket.clone(),
                    action.clone(),
                    result,
                ))
            },
        );
    }
    let Some(command) = command else {
        return Task::none();
    };
    let edit_command =
        command.get("command").and_then(Value::as_str) == Some("_typescript.applyWorkspaceEdit");
    if edit_command {
        if let Some(edit) = command.pointer("/arguments/0") {
            apply_workspace_edit(app, &ticket, &action.title, edit);
        }
        return Task::none();
    }
    let params = json!({
        "command": command.get("command"),
        "arguments": command.get("arguments").cloned().unwrap_or_else(|| json!([])),
    });
    request(ticket, "workspace/executeCommand", params, |_, result| {
        AssistMsg::Ran(result)
    })
}

fn say(app: &mut App, ticket: &Ticket, error: String) {
    if ticket.asked {
        app.files.notice = Some(error);
    }
}

pub(super) fn update(app: &mut App, message: AssistMsg) -> Task<Msg> {
    match message {
        AssistMsg::Complete => {
            app.files.editor_focus = true;
            return ask_completion(app, None, true);
        }
        AssistMsg::SignatureHelp => return ask_signature(app, true),
        AssistMsg::QuickFix => {
            app.files.editor_focus = true;
            return ask_fixes(app);
        }
        AssistMsg::Format => {
            app.files.editor_focus = true;
            return ask_format(app);
        }
        AssistMsg::Close => close(&mut app.files),
        AssistMsg::Pick(index) => {
            app.files.editor_focus = true;
            return accept(app, index);
        }
        AssistMsg::Choose(index) => {
            app.files.editor_focus = true;
            if let Some(mut fixes) = app.files.editor_ui.assist.fixes.take() {
                if index < fixes.list.len() {
                    let action = fixes.list.swap_remove(index);
                    return run_action(app, fixes.ticket, action, true);
                }
            }
        }
        AssistMsg::Completed(ticket, result) => {
            if app.files.editor_ui.assist.completion_wait != Some(ticket.id) {
                return Task::none();
            }
            app.files.editor_ui.assist.completion_wait = None;
            if !current(&app.files, &ticket) {
                return Task::none();
            }
            let raw = match result {
                Ok(raw) => raw,
                Err(error) => {
                    say(app, &ticket, error);
                    return Task::none();
                }
            };
            let Some(document) = active(&app.files) else {
                return Task::none();
            };
            let start = word_start(document, ticket.caret);
            let word = document.editor.buffer().slice(start, ticket.caret);
            let (items, incomplete) = lsp::completion(&raw);
            let shown = lsp::filtered(&items, &word);
            if shown.is_empty() {
                app.files.editor_ui.assist.completion = None;
                if ticket.asked {
                    app.files.notice = Some("No suggestions.".to_string());
                }
                return Task::none();
            }
            app.files.editor_ui.assist.completion = Some(Completion {
                ticket,
                start,
                items,
                shown,
                selected: 0,
                incomplete,
            });
        }
        AssistMsg::Signed(ticket, result) => {
            if app.files.editor_ui.assist.signature_wait != Some(ticket.id) {
                return Task::none();
            }
            app.files.editor_ui.assist.signature_wait = None;
            if !current(&app.files, &ticket) {
                return Task::none();
            }
            match result {
                Ok(raw) => {
                    app.files.editor_ui.assist.signature =
                        lsp::signature(&raw).map(|found| (ticket, found));
                }
                Err(error) => say(app, &ticket, error),
            }
        }
        AssistMsg::Offered(ticket, result) => {
            if app.files.editor_ui.assist.fixes_wait != Some(ticket.id) {
                return Task::none();
            }
            app.files.editor_ui.assist.fixes_wait = None;
            if !current(&app.files, &ticket) {
                return Task::none();
            }
            match result.map(|raw| lsp::actions(&raw)) {
                Ok(list) if list.is_empty() => {
                    app.files.notice = Some("No quick fixes here.".to_string());
                }
                Ok(list) => {
                    app.files.editor_ui.assist.completion = None;
                    app.files.editor_ui.assist.fixes = Some(Fixes {
                        ticket,
                        list,
                        selected: 0,
                    });
                }
                Err(error) => say(app, &ticket, error),
            }
        }
        AssistMsg::Formatted(ticket, result) => {
            if app.files.editor_ui.assist.format_wait != Some(ticket.id) {
                return Task::none();
            }
            app.files.editor_ui.assist.format_wait = None;
            if !current(&app.files, &ticket) {
                app.files.notice = Some("The text changed before it was formatted.".to_string());
                return Task::none();
            }
            match result {
                Ok(raw) => {
                    let edits = lsp::text_changes(Some(&raw));
                    let changes = active(&app.files)
                        .and_then(|document| lsp::changes(document.editor.buffer(), &edits));
                    match changes {
                        Some(changes) if !changes.is_empty() => {
                            apply_changes(&mut app.files, changes);
                        }
                        _ => app.files.notice = Some("Nothing to format.".to_string()),
                    }
                }
                Err(error) => app.files.notice = Some(error),
            }
        }
        AssistMsg::Resolved(ticket, result) => {
            if let Ok(item) = result {
                resolved(app, &ticket, &item);
            }
        }
        AssistMsg::ActionResolved(ticket, mut action, result) => match result {
            Ok(raw) => {
                action.raw = raw;
                return run_action(app, ticket, action, false);
            }
            Err(error) => app.files.notice = Some(error),
        },
        AssistMsg::Ran(result) => {
            if let Err(error) = result {
                app.files.notice = Some(error);
            }
        }
    }
    Task::none()
}

/// The keys the open lists take, and the ones that open them.
pub(super) fn key(
    app: &mut App,
    key: &Key,
    latin: Option<char>,
    modifiers: Modifiers,
) -> Option<Task<Msg>> {
    let control = modifiers.control() && !modifiers.alt();
    let shift = modifiers.shift();
    let plain = !modifiers.control() && !modifiers.alt() && !shift;
    // macOS changes the keyboard with Control+Space, so Option+Escape asks as well.
    let option = cfg!(target_os = "macos") && modifiers.alt() && !modifiers.control();
    if option && !shift && matches!(key, Key::Named(Named::Escape)) {
        return Some(ask_completion(app, None, true));
    }
    if control && matches!(key, Key::Named(Named::Space)) {
        return Some(if shift {
            ask_signature(app, true)
        } else {
            ask_completion(app, None, true)
        });
    }
    if control && !shift && latin == Some('.') {
        return Some(ask_fixes(app));
    }
    if shift && modifiers.alt() && !modifiers.control() && latin == Some('f') {
        return Some(ask_format(app));
    }
    let assist = &mut app.files.editor_ui.assist;
    let (count, selected) = match (&mut assist.fixes, &mut assist.completion) {
        (Some(fixes), _) => (fixes.list.len(), &mut fixes.selected),
        (None, Some(list)) => (list.shown.len(), &mut list.selected),
        (None, None) => {
            let escaped = matches!(key, Key::Named(Named::Escape));
            return (escaped && assist.signature.take().is_some()).then(Task::none);
        }
    };
    match key {
        Key::Named(Named::ArrowUp) if plain => {
            *selected = selected.checked_sub(1).unwrap_or(count.saturating_sub(1));
        }
        Key::Named(Named::ArrowDown) if plain => *selected = (*selected + 1) % count.max(1),
        Key::Named(Named::Enter | Named::Tab) if plain => {
            let at = *selected;
            return Some(if assist.fixes.is_some() {
                update(app, AssistMsg::Choose(at))
            } else {
                accept(app, at)
            });
        }
        Key::Named(Named::Escape) => close(&mut app.files),
        _ => {
            assist.fixes = None;
            return None;
        }
    }
    Some(Task::none())
}

/// The active text and caret before a key, to see afterwards what it did.
pub(super) fn before(state: &FilesState) -> Option<((u64, u64), usize)> {
    active(state).map(|document| (key_of(document), head(document)))
}

/// Opens, narrows or closes the lists after a key that reached the editor.
pub(super) fn after(
    app: &mut App,
    before: Option<((u64, u64), usize)>,
    typed: Option<&str>,
) -> Task<Msg> {
    let Some(document) = active(&app.files) else {
        return Task::none();
    };
    let now = (key_of(document), head(document));
    if before == Some(now) {
        return Task::none();
    }
    let edited = before.is_none_or(|(key, _)| key != now.0);
    let typed = typed
        .filter(|text| edited && text.chars().count() == 1)
        .and_then(|text| text.chars().next());
    let caret = now.1;
    let line = |at: usize| document.editor.buffer().position_of(at).line;
    let moved_away = app
        .files
        .editor_ui
        .assist
        .signature
        .as_ref()
        .is_some_and(|(ticket, _)| {
            caret < ticket.caret.saturating_sub(1)
                || line(caret) != line(ticket.caret.min(document.editor.buffer().len_chars()))
        });
    let narrowed = app
        .files
        .editor_ui
        .assist
        .completion
        .as_ref()
        .filter(|list| {
            edited
                && typed.is_none_or(is_word)
                && caret > list.start
                && word_start(document, caret) == list.start
        })
        .map(|list| {
            let word = document.editor.buffer().slice(list.start, caret);
            (lsp::filtered(&list.items, &word), list.incomplete)
        });
    if moved_away || typed == Some(')') {
        app.files.editor_ui.assist.signature = None;
    }
    let mut again = false;
    match (narrowed, &mut app.files.editor_ui.assist.completion) {
        (Some((shown, incomplete)), Some(list)) if !shown.is_empty() => {
            list.shown = shown;
            list.selected = 0;
            list.ticket.buffer = now.0;
            list.ticket.caret = caret;
            again = incomplete;
        }
        _ => {
            app.files.editor_ui.assist.completion = None;
            again |= typed.is_some_and(is_word);
        }
    }
    match typed {
        Some('(' | ',') => ask_signature(app, false),
        Some(c @ ('.' | '<' | '"' | '\'' | '/' | '@')) => ask_completion(app, Some(c), false),
        _ if again => ask_completion(app, None, false),
        _ => Task::none(),
    }
}
