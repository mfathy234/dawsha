//! The thread's own messages: copying, opening folds, following the latest row, find, the bells and diagrams.

use super::{App, Msg};
use crate::chat_compose::{detect_terminal_menu, screen_tail, SCREEN_ROWS};
use crate::chat_thread::{self, matches};
use crate::chat_view_state::{Diagram, Find};
use crate::diagram_draw::Colors;
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use iced::widget::{operation, svg, Id};
use iced::Task;
use std::sync::Arc;

pub mod comments;
pub mod confirm;
pub mod diagrams;
mod reveal;
pub mod summary;
pub mod watches;

/// What the person does in the thread, and what its background work answers.
#[derive(Debug, Clone)]
pub enum ChatViewMsg {
    Copy(String),
    Select(crate::chat_select::SelectMsg),
    Toggle(String),
    Scrolled {
        fraction: f32,
        top: f32,
        near: bool,
    },
    /// A jump found its row and is scrolling the thread there.
    Revealed(f32),
    Latest,
    FindOpen,
    FindText(String),
    FindStep(i8),
    FindClose,
    Bell(String),
    DiagramDrawn(Colors, String, Result<(Arc<str>, f32), String>),
    /// The list "Add to notes" opens under a diagram.
    NoteMenu(Option<String>),
    /// Keep a diagram in a new note, or at the end of the note with this id.
    ToNotes(String, Option<String>),
    OpenNote(String),
    DiagramOpen(String),
    DiagramClose,
    DiagramSave(String),
    Saved(Result<(), String>),
    Comment(comments::CommentMsg),
    SummaryOpen,
    SummaryRead(u64, Result<Vec<summary::SummaryTurn>, String>),
    SummaryEarlier,
    SummaryClose,
}

fn msg(message: ChatViewMsg) -> Msg {
    Msg::ChatView(message)
}

pub fn thread_id(session: SessionId) -> Id {
    Id::from(format!("chat-thread-{}", session.0))
}

pub fn find_id(session: SessionId) -> Id {
    Id::from(format!("chat-find-{}", session.0))
}

/// The pane whose chat is selected, which its widgets' ids carry.
fn owner(app: &App) -> SessionId {
    app.chat.selected().unwrap_or(SessionId(0))
}

/// The widget id of one thread row, so find can bring it into view.
pub fn row_id(session: SessionId, row: usize) -> Id {
    Id::from(format!("chat-row-{}-{row}", session.0))
}

pub(super) fn update(app: &mut App, message: ChatViewMsg) -> Task<Msg> {
    match message {
        ChatViewMsg::Copy(text) => {
            app.status = "Copied".into();
            return iced::clipboard::write(text);
        }
        ChatViewMsg::Select(message) => return super::chat_select::update(app, message),
        ChatViewMsg::Toggle(key) => {
            app.chat.view.toggle(key);
            return hold(app);
        }
        ChatViewMsg::Scrolled {
            fraction,
            top,
            near,
        } => {
            app.chat.view.scrolled_up = !near;
            app.chat.view.top = top;
            return super::chat::scrolled(app, fraction);
        }
        ChatViewMsg::Revealed(top) => app.chat.view.top = top,
        ChatViewMsg::Latest => {
            app.chat.view.scrolled_up = false;
            return follow(app);
        }
        ChatViewMsg::FindOpen => {
            let find = app.chat.view.find.get_or_insert_with(Find::default);
            let query = find.query.clone();
            search(app, query);
            return Task::batch([
                operation::focus(find_id(owner(app))),
                operation::select_all(find_id(owner(app))),
            ]);
        }
        ChatViewMsg::FindText(query) => {
            search(app, query);
            return show_current(app);
        }
        ChatViewMsg::FindStep(step) => {
            if let Some(find) = app.chat.view.find.as_mut() {
                let count = find.found.len();
                if count > 0 {
                    let step = if step < 0 { count - 1 } else { 1 };
                    find.current = (find.current + step) % count;
                }
            }
            return show_current(app);
        }
        ChatViewMsg::FindClose => {
            if let Some(find) = app.chat.view.find.take() {
                for key in find.opened {
                    app.chat.view.open.remove(&key);
                    app.turns.open_tools.remove(&key);
                }
            }
        }
        ChatViewMsg::Bell(id) => {
            let watched = &mut app.chat.view.watched;
            match watched.iter().position(|held| *held == id) {
                Some(at) => drop(watched.remove(at)),
                None => watched.push(id),
            }
        }
        ChatViewMsg::NoteMenu(source) => app.chat.view.note_menu = source,
        ChatViewMsg::ToNotes(source, into) => {
            app.chat.view.note_menu = None;
            let (note, saved) = crate::app::notebook::diagrams::add_from_chat(app, &source, into);
            if let Some(note) = note {
                app.chat.view.noted.insert(source, note);
            }
            return saved;
        }
        ChatViewMsg::OpenNote(id) => {
            return crate::app::notebook::diagrams::open_from_chat(app, &id)
        }
        ChatViewMsg::DiagramDrawn(colors, source, result) => {
            let drawn = match result {
                Ok((picture, width)) => {
                    Diagram::Drawn(svg::Handle::from_memory(picture.as_bytes().to_vec()), width)
                }
                Err(error) => Diagram::Failed(error),
            };
            // The drawings of earlier themes are not shown again.
            let diagrams = &mut app.chat.view.diagrams;
            diagrams.retain(|(_, text), _| *text != source);
            diagrams.insert((colors, source), drawn);
        }
        ChatViewMsg::DiagramOpen(source) => app.chat.view.large_diagram = Some(source),
        ChatViewMsg::DiagramClose => app.chat.view.large_diagram = None,
        ChatViewMsg::DiagramSave(source) => return diagrams::save(app, source),
        ChatViewMsg::Saved(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
        ChatViewMsg::Comment(message) => return comments::update(app, message),
        ChatViewMsg::SummaryOpen => return summary::open(app),
        ChatViewMsg::SummaryRead(request, result) => summary::read(app, request, result),
        ChatViewMsg::SummaryEarlier => {
            if let Some(summary) = app.chat.view.summary.as_mut() {
                summary.shown += summary::PAGE;
            }
        }
        ChatViewMsg::SummaryClose => app.chat.view.summary = None,
    }
    Task::none()
}

/// Keeps the newest row in sight unless the person scrolled up to read.
pub(super) fn follow(app: &App) -> Task<Msg> {
    if !app.chat.shown || app.chat.view.scrolled_up || app.chat.view.find.is_some() {
        return Task::none();
    }
    operation::snap_to(thread_id(owner(app)), operation::RelativeOffset::END)
}

/// Scrolls a thread that was drawn anew to where it stood: the newest row, or the place the person was reading.
pub(super) fn back_to_place(
    session: SessionId,
    view: &crate::chat_view_state::ViewState,
) -> Task<Msg> {
    if view.scrolled_up {
        let offset = operation::AbsoluteOffset {
            x: 0.0,
            y: view.top,
        };
        return operation::scroll_to(thread_id(session), offset);
    }
    operation::snap_to(thread_id(session), operation::RelativeOffset::END)
}

/// Keeps the thread where it is while a row opens or closes: one that follows the newest row would otherwise move
/// the pressed row up.
pub(super) fn hold(app: &App) -> Task<Msg> {
    operation::scroll_by(
        thread_id(owner(app)),
        operation::AbsoluteOffset { x: 0.0, y: 0.0 },
    )
}

/// Scrolls the thread to one of its rows, which is built for it wherever the thread is now.
pub(super) fn show_row(app: &mut App, session: SessionId, row: usize) -> Task<Msg> {
    app.chat.view.keep_row = Some(row);
    reveal::reveal(thread_id(session), row_id(session, row))
}

fn show_current(app: &mut App) -> Task<Msg> {
    let found = app.chat.view.find.as_ref();
    let row = found.and_then(|find| find.found.get(find.current));
    let Some(row) = row.map(|(row, _)| *row) else {
        return Task::none();
    };
    show_row(app, owner(app), row)
}

/// The turns behind the thread's rows, in order; None for a divider.
pub fn turns_by_row(app: &App) -> Vec<Option<&Turn>> {
    let mut turns = Vec::new();
    for stretch in &app.chat.stretches {
        if stretch.divider.is_some() {
            turns.push(None);
        }
        turns.extend(stretch.turns.iter().map(Some));
    }
    turns
}

/// Finds every match in the thread and opens what hides one.
fn search(app: &mut App, query: String) {
    let turns: Vec<Option<Turn>> = turns_by_row(app).into_iter().map(|t| t.cloned()).collect();
    let skip = turns.len().saturating_sub(crate::chat::ROWS_MAX);
    let refs: Vec<Option<&Turn>> = turns.iter().map(Option::as_ref).collect();
    let entries = chat_thread::entries(&refs);
    let mut found = Vec::new();
    let mut opened = Vec::new();
    let session = app.chat.active_session().map_or(0, |session| session.0);
    let needle = query.trim().to_string();
    for (row, turn) in refs.iter().enumerate().skip(skip) {
        let Some(turn) = turn.filter(|_| !needle.is_empty()) else {
            continue;
        };
        // A tool row counts once, however often its command or output says the words.
        let count = if turn.role == "tool" {
            usize::from(open_tool(app, turn, &needle, &mut opened))
        } else {
            open_message(app, turn, &needle, (session, row), &mut opened)
        };
        if let Some(group) = group_of(&entries, row).filter(|_| count > 0) {
            open_key(app, group, &mut opened);
        }
        found.extend((0..count).map(|at| (row, at)));
    }
    if let Some(find) = app.chat.view.find.as_mut() {
        find.query = query;
        find.current = 0;
        find.found = found;
        find.opened.extend(opened);
    }
}

fn group_of(entries: &[chat_thread::Entry], wanted: usize) -> Option<String> {
    entries.iter().find_map(|entry| match entry {
        chat_thread::Entry::Group { key, rows, .. } if rows.contains(&wanted) => Some(key.clone()),
        _ => None,
    })
}

fn open_key(app: &mut App, key: String, opened: &mut Vec<String>) {
    if app.chat.view.open.insert(key.clone()) {
        opened.push(key);
    }
}

/// Whether a tool row holds the words, after opening its output when only that does.
fn open_tool(app: &mut App, turn: &Turn, needle: &str, opened: &mut Vec<String>) -> bool {
    let Some(call) = turn.tool.as_ref() else {
        return false;
    };
    let hidden = !matches(&chat_thread::hidden_text(call), needle).is_empty();
    if hidden && app.turns.open_tools.insert(call.id.clone()) {
        opened.push(call.id.clone());
    }
    hidden || !matches(&call.target, needle).is_empty()
}

/// How many matches a message draws, after opening the fold that hides any of them.
fn open_message(
    app: &mut App,
    turn: &Turn,
    needle: &str,
    (session, row): (u64, usize),
    opened: &mut Vec<String>,
) -> usize {
    let text = if turn.role == "notice" {
        &turn.detail
    } else {
        &turn.text
    };
    let doc = app.chat.view.doc(text);
    let mut runs = Vec::new();
    chat_thread::runs(&doc, &mut runs);
    let count: usize = runs.iter().map(|run| matches(run, needle).len()).sum();
    if count == 0 {
        return 0;
    }
    let (shown, hidden) = app.chat.fold(row, text);
    if turn.role == "notice" {
        open_key(app, format!("n:{session}:{row}"), opened);
    } else if hidden > 0 && matches(shown, needle).len() < matches(text, needle).len() {
        open_key(app, chat_thread::fold_key(session, row), opened);
    } else if hidden > 0
        && !app
            .chat
            .view
            .open
            .contains(&chat_thread::fold_key(session, row))
    {
        let doc = app.chat.view.doc(shown);
        let mut runs = Vec::new();
        chat_thread::runs(&doc, &mut runs);
        return runs.iter().map(|run| matches(run, needle).len()).sum();
    }
    count
}

/// Esc in the chat stops a working agent, as it does in its terminal. It is the only sender of that key, and sends
/// nothing while the agent asks something, where it would answer no.
pub(super) fn interrupt(app: &mut App) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    if !app.show_resume && working(app, session) && !asking(app, session) {
        app.send(Message::Input {
            session,
            bytes: vec![0x1b],
        });
    }
    Task::none()
}

fn asking(app: &App, session: SessionId) -> bool {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .is_some_and(|pane| {
            let tail = screen_tail(&pane.reading_lines(), SCREEN_ROWS);
            super::pr_watch::asks_approval(pane) || detect_terminal_menu(&tail)
        })
}

pub fn working(app: &App, session: SessionId) -> bool {
    app.panes
        .iter()
        .any(|pane| pane.snapshot.session == session && pane.activity == Some(RuleState::Working))
}

pub use diagrams::{draw as draw_diagrams, drawn as drawn_diagram, language, recolor, Language};
pub(super) use watches::check as check_watches;
pub use watches::watchable;
