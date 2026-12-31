//! The message box's messages: typing, keys, completion, history, the model and context menus and what is kept back.

use super::saved_prompts::SavedMsg;
use super::{position, App, Msg};
use crate::chat::{composer_bytes, suggestions};
use crate::chat_compose::{
    completion_token, list_files, ranked, ChatMenu, Complete, Listing, Row, RowAction, TokenKind,
};
use crate::model_list::{handle, kind_of, maker_of, same_model, short_name, shown, Picker};
use crate::saved_prompts::{one_line, text_to_save};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_models::Model;
use iced::widget::text_editor::{Action, Edit};
use iced::Task;
use std::collections::HashSet;
use std::sync::Arc;

pub const PICKER_SEARCH: &str = "model-search";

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
    /// The model list's search field.
    Search(String),
    PickerEnter,
    Compact,
    AskClear(SessionId),
    Clear,
    CancelClear,
    DismissNote,
    Preview(Model),
    ClosePreview,
    TogglePlan,
    EditPending(u64),
    CancelPending(u64),
    /// Shows an attached picture large, or closes it.
    View(Option<String>),
    /// Edit a note attached to one quoted reply.
    QuoteComment(usize, String),
    /// Remove one quoted reply from this session's draft.
    RemoveQuote(usize),
    /// Return from a quote comment to the message text.
    QuoteCommentSubmit,
    /// Open or close the parked message list.
    ParkedList(bool),
    /// Restore one parked message by id.
    ParkedBring(String),
    /// Ask before removing a parked message.
    ParkedRemoveAsk(String),
    /// Confirm or cancel removing the parked message.
    ParkedRemove(bool),
    /// Park the current draft or bring back the newest parked one.
    Park,
}

pub(super) fn update(app: &mut App, message: ComposeMsg) -> Task<Msg> {
    match message {
        ComposeMsg::Edit(action) => return edited(app, action),
        ComposeMsg::Paste => {
            return iced::clipboard::read().map(|text| Msg::Compose(ComposeMsg::Pasted(text)))
        }
        ComposeMsg::Pasted(text) => return pasted(app, text),
        ComposeMsg::Key(key) => return pressed(app, key),
        ComposeMsg::Park => return super::chat_park::toggle(app),
        ComposeMsg::Stop => return super::chat_view::interrupt(app),
        ComposeMsg::Pick(index) => return pick(app, index),
        ComposeMsg::Files(folder, files) => {
            app.chat.compose.files_loading = false;
            app.chat.compose.files = Some((folder, files));
            return complete(app);
        }
        ComposeMsg::Menu(menu) => {
            if menu == Some(ChatMenu::Model) {
                return picker(app);
            }
            let open = app.chat.compose.menu;
            app.chat.compose.menu = if open == menu { None } else { menu };
            app.chat.picker = None;
        }
        ComposeMsg::Search(query) => {
            if let Some(picker) = app.chat.picker.as_mut() {
                picker.query = query;
                picker.selected = 0;
            }
        }
        ComposeMsg::PickerEnter => return picker_key(app, BoxKey::Enter),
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
        ComposeMsg::Preview(model) => preview(app, &model),
        ComposeMsg::ClosePreview => app.chat.compose.preview = None,
        ComposeMsg::TogglePlan => app.chat.compose.plan_open ^= true,
        ComposeMsg::EditPending(id) => {
            let draft = app.chat.draft.clone();
            if let Some(text) = app.chat.compose.take_back(id, &draft) {
                app.chat.set_draft(&text);
            }
        }
        ComposeMsg::View(path) => app.chat.compose.viewing = path,
        ComposeMsg::QuoteComment(index, comment) => {
            if let Some(session) = app.chat.active_session() {
                if let Some(quotes) = app.chat.quotes.get_mut(&session) {
                    quotes.comment(index, comment);
                }
            }
        }
        ComposeMsg::RemoveQuote(index) => {
            if let Some(session) = app.chat.active_session() {
                if let Some(quotes) = app.chat.quotes.get_mut(&session) {
                    quotes.remove(index);
                }
            }
        }
        ComposeMsg::QuoteCommentSubmit => {
            app.chat.quote_comment_focused = false;
            if let Some(session) = app.chat.active_session() {
                return iced::widget::operation::focus(super::composer_id(session));
            }
        }
        ComposeMsg::ParkedList(open) => {
            app.chat.parked_open = open;
            app.chat.parked_remove = None;
        }
        ComposeMsg::ParkedBring(id) => return super::chat_park::bring(app, &id),
        ComposeMsg::ParkedRemoveAsk(id) => app.chat.parked_remove = Some(id),
        ComposeMsg::ParkedRemove(yes) => {
            let id = app.chat.parked_remove.take();
            if yes {
                if let Some(id) = id {
                    super::chat_park::remove(app, &id);
                }
            }
        }
        ComposeMsg::CancelPending(id) => app.chat.compose.pending.retain(|p| p.id != id),
    }
    Task::none()
}

/// What another model would be handed, to read before switching.
fn preview(app: &mut App, model: &Model) {
    app.chat.compose.menu = None;
    app.chat.picker = None;
    let kind = kind_of(model.maker);
    let member = super::chat_switch::members(app)
        .into_iter()
        .find(|session| {
            position(app, *session)
                .is_some_and(|at| maker_of(app.panes[at].kind, app.panes[at].local) == model.maker)
        });
    let handover = super::chat::build_handover(app, member.unwrap_or(SessionId(0)), kind);
    app.chat.compose.preview = Some((short_name(model), handover.text));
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
    app.chat.picker = None;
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
            if app.models.catalog.is_none() {
                refresh = Task::batch([refresh, read_models(app)]);
            }
            let files = ranked(&listing, &token.query, &recent_files(app));
            with_models(app, &token.query, files)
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

/// The models that can be asked once, over the files that match.
fn with_models(app: &App, query: &str, mut files: Vec<Row>) -> Vec<Row> {
    let all = app.models.now().models;
    let mut rows: Vec<Row> = all
        .iter()
        .filter(|model| crate::chat::fuzzy_score(query, &handle(model, &all)).is_some())
        .map(|model| Row {
            group: None,
            name: handle(model, &all),
            description: crate::model_list::full_name(model),
            kind: String::new(),
            action: RowAction::Insert(format!("@{} ", handle(model, &all))),
        })
        .collect();
    if let Some(first) = rows.first_mut() {
        first.group = Some("Ask once");
        if let Some(file) = files.first_mut() {
            file.group = Some("Files");
        }
    }
    rows.append(&mut files);
    rows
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

/// Opens or closes the model list, reading what there is to pick.
fn picker(app: &mut App) -> Task<Msg> {
    if app.chat.picker.take().is_some() {
        app.chat.compose.menu = None;
        return Task::none();
    }
    app.chat.compose.menu = Some(ChatMenu::Model);
    let chosen = super::chat_switch::chosen(app).model;
    let selected = shown(&app.models.now(), "")
        .iter()
        .position(|model| same_model(model, &chosen) && !chosen.id.is_empty())
        .unwrap_or(0);
    app.chat.picker = Some(Picker {
        query: String::new(),
        selected,
    });
    Task::batch([
        read_models(app),
        iced::widget::operation::focus(iced::widget::Id::new(PICKER_SEARCH)),
    ])
}

/// Reads the model list off the window's thread, unless a read runs.
pub(super) fn read_models(app: &mut App) -> Task<Msg> {
    if app.models.loading {
        return Task::none();
    }
    app.models.loading = true;
    let more = app.settings.more.clone();
    crate::work::perform(
        async move {
            let addresses = crate::model_search::addresses(&more);
            crate::model_list::read_catalog(&addresses)
        },
        Msg::Models,
    )
}

/// The arrows and Enter of the open model list.
pub(super) fn picker_key(app: &mut App, key: BoxKey) -> Task<Msg> {
    let catalog = app.models.now();
    let Some(picker) = app.chat.picker.as_mut() else {
        return Task::none();
    };
    let listed = shown(&catalog, &picker.query);
    match key {
        BoxKey::Up => picker.selected = picker.selected.saturating_sub(1),
        BoxKey::Down => {
            picker.selected = (picker.selected + 1).min(listed.len().saturating_sub(1));
        }
        BoxKey::Enter => {
            if let Some(model) = listed.into_iter().nth(picker.selected) {
                return super::chat_switch::update(app, super::SwitchMsg::Choose(model));
            }
        }
        _ => {
            app.chat.picker = None;
            app.chat.compose.menu = None;
        }
    }
    Task::none()
}
