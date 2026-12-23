//! The find bar over a terminal: opening, stepping through the matches and keeping them up to date.

use super::term_tools::{ask, scroll_to};
use super::{position, App, Msg};
use crate::pane::Pane;
use crate::term_find::{search, Find, Flag};
use crate::term_state::Want;
use dawsha_core::ids::SessionId;
use iced::widget::operation;
use iced::Task;
use std::time::Duration;

const STALE: Duration = Duration::from_millis(600);

#[derive(Debug, Clone)]
pub enum FindMsg {
    Open,
    Query(String),
    Toggle(Flag),
    Step(i8),
    Submit,
    Close,
}

pub fn field_id() -> iced::widget::Id {
    iced::widget::Id::new("term-find")
}

pub(super) fn update(app: &mut App, message: FindMsg) -> Task<Msg> {
    match message {
        FindMsg::Open => return open(app),
        FindMsg::Query(query) => {
            if let Some((_, find)) = app.term.find.as_mut() {
                find.query = query;
            }
        }
        FindMsg::Toggle(flag) => {
            if let Some((_, find)) = app.term.find.as_mut() {
                let option = match flag {
                    Flag::Case => &mut find.options.case,
                    Flag::Word => &mut find.options.word,
                    Flag::Regex => &mut find.options.regex,
                };
                *option = !*option;
            }
        }
        FindMsg::Step(direction) => {
            let Some((session, find)) = app.term.find.as_mut() else {
                return Task::none();
            };
            let (session, count) = (*session, find.found.len());
            if count > 0 {
                let step = if direction < 0 { count - 1 } else { 1 };
                find.current = (find.current + step) % count;
            }
            return reveal(app, session);
        }
        FindMsg::Submit => {
            let direction = if app.modifiers.shift() { -1 } else { 1 };
            return update(app, FindMsg::Step(direction));
        }
        FindMsg::Close => {
            app.term.find = None;
            return Task::none();
        }
    }
    let Some(session) = app.term.find.as_ref().map(|(session, _)| *session) else {
        return Task::none();
    };
    research(app, session, true);
    reveal(app, session)
}

fn open(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Task::none();
    };
    let session = pane.snapshot.session;
    let selected = pane
        .selection
        .map(|selection| pane.selected_text(selection))
        .filter(|text| !text.is_empty() && !text.contains('\n'));
    let kept = app.term.find.take().filter(|(s, _)| *s == session);
    let mut find = kept.map_or_else(Find::default, |(_, find)| find);
    if let Some(text) = selected {
        find.query = text;
    }
    app.term.find = Some((session, find));
    research(app, session, true);
    ask(app, session, Want::Find);
    Task::batch([
        operation::focus(field_id()),
        operation::select_all(field_id()),
    ])
}

/// Searches the rows kept for the session, or the screen when there is no history (a full-screen program).
fn research(app: &mut App, session: SessionId, fresh: bool) {
    let screen = position(app, session).and_then(|i| app.panes.get(i));
    let Some((_, find)) = app.term.find.as_mut().filter(|(s, _)| *s == session) else {
        return;
    };
    let cache = app.term.cache.get(&session).filter(|c| !c.rows.is_empty());
    let before = find.found.len();
    let from_end = before.saturating_sub(find.current);
    find.found = match (cache, screen) {
        (Some(cache), _) => search(&cache.rows, &find.query, find.options),
        (None, Some(pane)) => search(&screen_rows(pane), &find.query, find.options),
        (None, None) => Vec::new(),
    };
    let total = find.found.len();
    find.current = if fresh || before == 0 {
        total.saturating_sub(1)
    } else {
        total.saturating_sub(from_end)
    }
    .min(total.saturating_sub(1));
}

fn screen_rows(pane: &Pane) -> Vec<dawsha_core::message::HistoryRow> {
    pane.snapshot
        .lines
        .iter()
        .map(|line| dawsha_core::message::HistoryRow {
            text: line.clone(),
            ..Default::default()
        })
        .collect()
}

pub(super) fn arrived(app: &mut App, session: SessionId) {
    research(app, session, false);
}

/// Reads the history again while the bar is open and output may have moved the rows.
pub(super) fn refresh(app: &mut App) {
    let Some(session) = app.term.find.as_ref().map(|(session, _)| *session) else {
        return;
    };
    if position(app, session).is_none() {
        app.term.find = None;
        return;
    }
    let stale = app
        .term
        .cache
        .get(&session)
        .is_none_or(|c| c.at.elapsed() > STALE);
    if stale && !app.term.pending.values().any(|(s, _)| *s == session) {
        ask(app, session, Want::Find);
    }
}

/// Scrolls so that the current match is on screen.
pub(super) fn reveal(app: &mut App, session: SessionId) -> Task<Msg> {
    let Some(pane) = position(app, session).and_then(|i| app.panes.get(i)) else {
        return Task::none();
    };
    let row = app
        .term
        .find
        .as_ref()
        .and_then(|(_, find)| find.found.get(find.current))
        .and_then(|found| found.spans.first())
        .map(|span| span.0);
    let (Some(row), Some(cache)) = (row, app.term.cache.get(&session)) else {
        return Task::none();
    };
    let (top, rows) = (cache.top(pane.offset), usize::from(pane.snapshot.rows));
    if (top..top + rows).contains(&row) {
        return Task::none();
    }
    let above = row.saturating_sub(rows / 2);
    let offset = u32::try_from(cache.screen_top.saturating_sub(above)).unwrap_or(u32::MAX);
    scroll_to(app, session, offset)
}
