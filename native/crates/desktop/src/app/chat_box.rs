//! The message box's messages: typing, keys, completion, history, the model and context menus and what is kept back.

use super::saved_prompts::SavedMsg;
use super::{position, App, Msg};
use crate::chat::{composer_bytes, suggestions};
use crate::chat_compose::{
    completion_token, list_files, ranked, ChatMenu, Complete, Listing, Row, RowAction, TokenKind,
    CLAUDE_EFFORTS,
};
use crate::pane::Kind;
use crate::saved_prompts::{one_line, text_to_save};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::widget::text_editor::{Action, Edit};
use iced::Task;
use std::collections::HashSet;
use std::sync::Arc;

/// A key the message box treats its own way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKey {
    Enter,
    Up,
    Down,
    Tab,
    Escape,
}

#[derive(Debug, Clone)]
pub enum ComposeMsg {
    Edit(Action),
    /// Ctrl+V in the box: the clipboard is read once.
    Paste,
    Pasted(Option<String>),
    Key(BoxKey),
    Stop,
    Pick(usize),
    Files(String, Arc<Listing>),
    Menu(Option<ChatMenu>),
    Model(&'static str),
    Effort(&'static str),
    ModelInAgent,
    Compact,
    AskClear(SessionId),
    Clear,
    CancelClear,
    DismissNote,
    Preview(SessionId),
    ClosePreview,
    TogglePlan,
    EditPending(u64),
    CancelPending(u64),
    /// Shows an attached picture large, or closes it.
    View(Option<String>),
    /// The agents whose command was not found.
    Missing(Vec<Kind>),
}

pub(super) fn update(app: &mut App, message: ComposeMsg) -> Task<Msg> {
    match message {
        ComposeMsg::Edit(action) => return edited(app, action),
        ComposeMsg::Paste => {
            return iced::clipboard::read().map(|text| Msg::Compose(ComposeMsg::Pasted(text)))
        }
        ComposeMsg::Pasted(text) => return pasted(app, text),
        ComposeMsg::Key(key) => return pressed(app, key),
        ComposeMsg::Stop => return super::chat_view::interrupt(app),
        ComposeMsg::Pick(index) => return pick(app, index),
        ComposeMsg::Files(folder, files) => {
            app.chat.compose.files_loading = false;
            app.chat.compose.files = Some((folder, files));
            return complete(app);
        }
        ComposeMsg::Menu(menu) => {
            let open = app.chat.compose.menu;
            app.chat.compose.menu = if open == menu { None } else { menu };
            if app.chat.compose.menu == Some(ChatMenu::Agents) {
                return crate::work::perform(
                    async { crate::agent_versions::missing() },
                    |agents| Msg::Compose(ComposeMsg::Missing(agents)),
                );
            }
        }
        ComposeMsg::Model(id) => return model(app, id),
        ComposeMsg::Effort(level) => return effort(app, level),
        ComposeMsg::ModelInAgent => return command(app, "/model"),
        ComposeMsg::Compact => {
            app.chat.compose.note_dismissed = true;
            return command(app, "/compact");
        }
        ComposeMsg::AskClear(session) => {
            app.chat.compose.menu = None;
            app.chat.compose.clearing = Some(session);
        }
        ComposeMsg::Clear => {
            let asked = app.chat.compose.clearing.take();
            if asked.is_some() && asked == app.chat.active_session() {
                return command(app, "/clear");
            }
        }
        ComposeMsg::CancelClear => app.chat.compose.clearing = None,
        ComposeMsg::DismissNote => app.chat.compose.note_dismissed = true,
        ComposeMsg::Preview(to) => preview(app, to),
        ComposeMsg::ClosePreview => app.chat.compose.preview = None,
        ComposeMsg::TogglePlan => app.chat.compose.plan_open ^= true,
        ComposeMsg::EditPending(id) => {
            let draft = app.chat.draft.clone();
            if let Some(text) = app.chat.compose.take_back(id, &draft) {
                app.chat.set_draft(&text);
            }
        }
        ComposeMsg::View(path) => app.chat.compose.viewing = path,
        ComposeMsg::Missing(agents) => app.chat.compose.missing = agents,
        ComposeMsg::CancelPending(id) => app.chat.compose.pending.retain(|p| p.id != id),
    }
    Task::none()
}

/// What another agent would be handed, to read before switching.
fn preview(app: &mut App, to: SessionId) {
    app.chat.compose.menu = None;
    let Some(at) = position(app, to) else {
        return;
    };
    let handover = super::chat::build_handover(app, to, app.panes[at].kind);
    app.chat.compose.preview = Some((to, handover.text));
}

fn edited(app: &mut App, action: Action) -> Task<Msg> {
    let changes = action.is_edit();
    let pasted = matches!(action, Action::Edit(Edit::Paste(_)));
    app.chat.compose.editor.perform(action);
    if changes {
        app.chat.draft = app.chat.compose.editor.text();
        app.chat.compose.history_at = None;
    }
    if pasted {
        app.chat.compose.complete = None;
        return Task::none();
    }
    complete(app)
}

/// Text goes into the box; without any, a copied picture is attached.
fn pasted(app: &mut App, text: Option<String>) -> Task<Msg> {
    match text.filter(|text| !text.is_empty()) {
        Some(text) if !app.chat.compose.screen.blocked() => {
            edited(app, Action::Edit(Edit::Paste(Arc::new(text))))
        }
        Some(_) => Task::none(),
        None => super::chat::paste_image(),
    }
}

fn pressed(app: &mut App, key: BoxKey) -> Task<Msg> {
    if let Some(list) = &mut app.chat.compose.complete {
        match key {
            BoxKey::Up => list.selected = list.selected.saturating_sub(1),
            BoxKey::Down => list.selected = (list.selected + 1).min(list.rows.len() - 1),
            BoxKey::Enter | BoxKey::Tab => {
                let selected = list.selected;
                return pick(app, selected);
            }
            BoxKey::Escape => app.chat.compose.complete = None,
        }
        return Task::none();
    }
    match key {
        BoxKey::Enter => return super::chat::send(app),
        BoxKey::Up => recall(app, -1),
        BoxKey::Down => recall(app, 1),
        BoxKey::Escape => return escape(app),
        BoxKey::Tab => return crate::ui::focus_nav::go(crate::ui::focus_nav::Move::Next),
    }
    Task::none()
}

fn escape(app: &mut App) -> Task<Msg> {
    if app.chat.compose.menu.take().is_some() {
        return Task::none();
    }
    if let Some((_, draft)) = app.chat.compose.history_at.take() {
        app.chat.set_draft(&draft);
        return Task::none();
    }
    super::chat_view::interrupt(app)
}

fn recall(app: &mut App, direction: i8) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    let draft = app.chat.draft.clone();
    if let Some(text) = app.chat.compose.recall(session, &draft, direction) {
        app.chat.set_draft(&text);
    }
}

/// Works out what to offer for the word being typed; files are listed off the window's thread.
pub(super) fn complete(app: &mut App) -> Task<Msg> {
    let text = app.chat.compose.editor.text();
    let Some(token) = completion_token(&text, app.chat.compose.caret()) else {
        app.chat.compose.complete = None;
        app.chat.compose.listed_at = None;
        return Task::none();
    };
    let mut refresh = Task::none();
    let rows = match token.kind {
        TokenKind::Command => command_rows(app, &token.query),
        TokenKind::File => {
            let (listing, task) = files_of(app, token.start);
            let Some(listing) = listing else {
                return task;
            };
            refresh = task;
            ranked(&listing, &token.query, &recent_files(app))
        }
    };
    let same = app
        .chat
        .compose
        .complete
        .as_ref()
        .filter(|c| c.token == token);
    let selected = same.map_or(0, |c| c.selected.min(rows.len().saturating_sub(1)));
    app.chat.compose.complete = (!rows.is_empty()).then_some(Complete {
        token,
        rows,
        selected,
    });
    refresh
}

/// The listing held for the session's folder, and a fresh read when the box has just opened.
fn files_of(app: &mut App, at: usize) -> (Option<Arc<Listing>>, Task<Msg>) {
    let Some(folder) = session_folder(app) else {
        return (None, Task::none());
    };
    let compose = &mut app.chat.compose;
    let held = compose
        .files
        .as_ref()
        .filter(|(of, _)| *of == folder)
        .map(|(_, listing)| Arc::clone(listing));
    let fresh = held.is_some() && compose.listed_at == Some(at);
    if fresh || compose.files_loading {
        return (held, Task::none());
    }
    compose.files_loading = true;
    compose.listed_at = Some(at);
    let read = crate::work::perform(
        async move {
            let listing = Arc::new(list_files(&folder));
            (folder, listing)
        },
        |(folder, listing)| Msg::Compose(ComposeMsg::Files(folder, listing)),
    );
    (held, read)
}

fn session_folder(app: &App) -> Option<String> {
    app.chat
        .active_session()
        .and_then(|session| position(app, session))
        .and_then(|at| app.panes[at].launch.as_ref())
        .map(|launch| launch.cwd.clone())
}

/// The files this session's log shows it read or wrote, relative to its folder.
fn recent_files(app: &App) -> HashSet<String> {
    let Some(folder) = session_folder(app) else {
        return HashSet::new();
    };
    app.panel
        .session
        .inventory
        .files
        .iter()
        .filter_map(|file| file.path.strip_prefix(folder.as_str()))
        .map(|path| path.trim_start_matches(['/', '\\']).replace('\\', "/"))
        .collect()
}

fn command_rows(app: &App, query: &str) -> Vec<Row> {
    let mut rows: Vec<Row> = app
        .settings
        .saved_prompts
        .iter()
        .filter(|p| crate::chat::fuzzy_score(query, &p.name).is_some())
        .map(|p| Row {
            group: None,
            name: p.name.clone(),
            description: one_line(&p.text),
            kind: String::new(),
            action: RowAction::Saved(p.id.clone()),
        })
        .collect();
    let saving = text_to_save(&app.chat.draft).is_some_and(|text| !text.is_empty());
    if saving || (!query.is_empty() && "save".starts_with(query)) {
        rows.push(Row {
            group: None,
            name: "/save".into(),
            description: "Save the rest of this message as a prompt".into(),
            kind: String::new(),
            action: RowAction::Save,
        });
    }
    let saved = rows.len();
    rows.extend(
        suggestions(&format!("/{query}"), &app.chat.commands)
            .into_iter()
            .map(|command| {
                let name = command.name.trim_start_matches('/').to_string();
                Row {
                    group: None,
                    action: RowAction::Insert(format!("/{name} ")),
                    name: format!("/{name}"),
                    description: command.description,
                    kind: command.scope,
                }
            }),
    );
    if saved > 0 {
        rows[0].group = Some("Saved");
        if let Some(row) = rows.get_mut(saved) {
            row.group = Some("Commands");
        }
    }
    rows
}

fn pick(app: &mut App, index: usize) -> Task<Msg> {
    let Some(list) = app.chat.compose.complete.take() else {
        return Task::none();
    };
    let Some(row) = list.rows.get(index) else {
        return Task::none();
    };
    let insert = match &row.action {
        RowAction::Insert(text) => text.clone(),
        RowAction::Saved(id) => match app.settings.saved_prompts.iter().find(|p| p.id == *id) {
            Some(prompt) => prompt.text.clone(),
            None => return Task::none(),
        },
        RowAction::Save => return super::saved_prompts::apply(app, SavedMsg::AskSave),
    };
    let mut text = app.chat.compose.editor.text();
    let (start, end) = (list.token.start, list.token.end.min(text.len()));
    if text.get(start..end).is_none() {
        return Task::none();
    }
    text.replace_range(start..end, &insert);
    app.chat.set_draft(&text);
    app.chat.compose.move_caret(start + insert.len());
    if insert.ends_with('/') {
        return complete(app);
    }
    Task::none()
}

/// Types a slash command into the active agent, unless it cannot take one now.
fn command(app: &mut App, text: &str) -> Task<Msg> {
    app.chat.compose.menu = None;
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(at) = position(app, session).filter(|at| !app.panes[*at].ended()) else {
        return Task::none();
    };
    if app.chat.compose.screen.blocked() || super::pr_watch::asks_now(&app.panes[at]) {
        app.status = format!("{} cannot take a command right now.", app.panes[at].name);
        return Task::none();
    }
    let kind = app.panes[at].kind;
    let Some(bytes) = composer_bytes(text) else {
        return Task::none();
    };
    app.send(Message::Input { session, bytes });
    super::chat::submit_later(session, kind)
}

fn model(app: &mut App, id: &'static str) -> Task<Msg> {
    if app.chat.compose.screen.working || app.chat.active_kind() != Some(Kind::Claude) {
        return Task::none();
    }
    note(app, format!("Model set to {id}"));
    command(app, &format!("/model {id}"))
}

fn effort(app: &mut App, level: &'static str) -> Task<Msg> {
    let session = app.chat.active_session();
    if app.chat.compose.screen.working || !CLAUDE_EFFORTS.contains(&level) {
        return Task::none();
    }
    if let Some(session) = session {
        app.chat.compose.effort.insert(session, level.to_string());
    }
    note(app, format!("Effort set to {level}"));
    command(app, &format!("/effort {level}"))
}

fn note(app: &mut App, text: String) {
    if let Some(session) = app.chat.active_session() {
        app.chat.compose.quiet.push((session, text));
        let extra = app.chat.compose.quiet.len().saturating_sub(3);
        app.chat.compose.quiet.drain(..extra);
    }
}
