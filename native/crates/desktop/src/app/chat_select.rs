//! The thread's selection in the app: what the pointer and the keys change, and the text that is copied.

use super::chat_view::{turns_by_row, ChatViewMsg};
use super::{App, Msg};
use crate::chat::{Row, RowKind};
use crate::chat_select::{parts, Part, SelectMsg};
use crate::chat_thread::{entries, fold_key, Entry};
use dawsha_chat::ToolCard;
use iced::keyboard::{self, key::Named, Key};
use iced::widget::{operation, Id};
use iced::Task;
use std::collections::HashSet;

pub(super) fn update(app: &mut App, message: SelectMsg) -> Task<Msg> {
    let select = &mut app.chat.view.select;
    match message {
        SelectMsg::Press {
            from,
            to,
            shift,
            at,
        } => {
            select.press(from, to, shift);
            select.at = Some(at);
            // Focusing an id no widget has takes the caret out of the message box.
            return operation::focus(Id::new("chat-thread-selection"));
        }
        SelectMsg::Drag { to, at } => {
            select.drag(to);
            select.at = Some(at);
        }
        SelectMsg::Outside => {
            select.clear();
            select.at = None;
        }
        SelectMsg::Menu(at) => select.menu = select.range().map(|_| at),
        SelectMsg::Copy => {
            select.menu = None;
            return copy(app);
        }
        SelectMsg::Quote => {
            select.menu = None;
            let quote = selected_text(app);
            if !quote.trim().is_empty() {
                if let Some(session) = app.chat.active_session() {
                    let quotes = app
                        .chat
                        .quotes
                        .entry(session)
                        .or_insert_with(|| crate::quotes::QuoteList::new(session));
                    quotes.add(quote);
                    let index = quotes.items.len().saturating_sub(1);
                    app.chat.quote_comment_focused = true;
                    return operation::focus(Id::from(format!(
                        "chat-quote-comment-{}-{index}",
                        session.0
                    )));
                }
            }
        }
        SelectMsg::Keep => {
            select.menu = None;
            let keep = super::knowledge::KnowledgeMsg::AddFromChat;
            return super::update(app, Msg::Knowledge(keep));
        }
    }
    Task::none()
}

fn copy(app: &mut App) -> Task<Msg> {
    let text = selected_text(app);
    if text.is_empty() {
        return Task::none();
    }
    app.status = "Copied".into();
    iced::clipboard::write(text)
}

/// The keys the thread takes while it has the focus. None leaves the key to the rest of the chat.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if !app.chat.view.select.focused {
        return None;
    }
    let letter = |wanted: &str| {
        matches!(key, Key::Character(c) if c.eq_ignore_ascii_case(wanted))
            && modifiers.control()
            && !modifiers.alt()
    };
    if letter("c") {
        return Some(copy(app));
    }
    if letter("a") {
        let rows = app.chat.row_count();
        let first = rows.saturating_sub(crate::chat::ROWS_MAX);
        app.chat.view.select.all(first, rows);
        return Some(Task::none());
    }
    let select = &mut app.chat.view.select;
    let escape = matches!(key, Key::Named(Named::Escape));
    let shown = select.menu.is_some() || select.range().is_some();
    if escape && shown && app.chat.view.find.is_none() {
        app.chat.view.select.clear();
        return Some(Task::none());
    }
    None
}

/// Escape belongs to the selection rather than to an agent's waiting request.
pub(super) fn holds_escape(app: &App) -> bool {
    let select = &app.chat.view.select;
    select.menu.is_some() || select.range().is_some()
}

/// The selection as plain text, built from the turns in reading order.
pub fn selected_text(app: &App) -> String {
    let Some((from, to)) = app.chat.view.select.range() else {
        return String::new();
    };
    let rows = app.chat.rows();
    let hidden = folded_away(app);
    let row_parts = |at: usize| {
        rows.get(at)
            .filter(|_| !hidden.contains(&at))
            .map_or_else(Vec::new, |row| parts_of(app, at, row))
    };
    crate::chat_select::text(from, to, row_parts, rows.len())
}

/// The tool rows inside a closed run, which the thread does not draw.
fn folded_away(app: &App) -> HashSet<usize> {
    entries(&turns_by_row(app))
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Group { key, rows, .. } if !app.chat.view.open.contains(&key) => Some(rows),
            _ => None,
        })
        .flatten()
        .collect()
}

/// One row's blocks, matching what the thread draws for it.
fn parts_of(app: &App, place: usize, row: &Row) -> Vec<Part> {
    let view = &app.chat.view;
    let session = row.session.map_or(0, |session| session.0);
    let turn = turns_by_row(app).get(place).copied().flatten();
    match row.kind {
        RowKind::Divider => Vec::new(),
        RowKind::Tool => tool_parts(app, row),
        RowKind::Notice => {
            let mut out = vec![Part {
                text: row.text.clone(),
                ..Part::default()
            }];
            let detail = turn.map_or("", |turn| turn.detail.as_str());
            if !detail.is_empty() && view.open.contains(&format!("n:{session}:{place}")) {
                out.extend(parts(&view.doc(detail)));
            }
            out
        }
        RowKind::User | RowKind::Reply => {
            let (head, hidden) = app.chat.fold(place, &row.text);
            let open = view.open.contains(&fold_key(session, place));
            let shown = if open || hidden == 0 { &row.text } else { head };
            if row.text.is_empty() {
                return Vec::new();
            }
            parts(&view.doc(shown))
        }
    }
}

/// An opened call shows its plan or its output; a change's lines are not selectable.
fn tool_parts(app: &App, row: &Row) -> Vec<Part> {
    let Some(call) = row.tool.as_deref() else {
        return Vec::new();
    };
    if !app.turns.open_tools.contains(&call.id) || call.diff.is_some() {
        return Vec::new();
    }
    if let Some(ToolCard::Plan(plan)) = &call.card {
        return parts(&app.chat.view.doc(plan));
    }
    vec![Part {
        text: crate::chat_thread::printed(call),
        ..Part::default()
    }]
}

pub fn msg(message: SelectMsg) -> Msg {
    Msg::ChatView(ChatViewMsg::Select(message))
}
