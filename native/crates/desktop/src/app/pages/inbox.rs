//! The Inbox page's messages and keys. An answer is typed only into the session it was shown for, while that session
//! still waits on the same screen; a written reply goes in as pasted text behind the prompt guard.

use super::PageMsg;
use crate::app::{App, Layout, Msg};
use crate::chat::{submit_delay, SUBMIT};
use crate::frame::model::State;
use crate::home_needs::QuickReply;
use crate::inbox_page::{self, Entry, Question};
use crate::pane::{Pane, STATUS_TAIL_ROWS};
use dawsha_core::message::Message;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const REPLY_ID: &str = "inbox-reply";
const DETAIL_EVERY: Duration = Duration::from_secs(3);
const CHANGED: &str = "That request changed. Open the session to review it.";

/// The last thing the person asked a session and the start of its last reply.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detail {
    pub asked: Option<String>,
    pub reply: Option<String>,
}

/// A message of the Inbox.
#[derive(Debug, Clone)]
pub enum InboxMsg {
    Select(u64),
    /// Type this reply, if the session still shows the screen it was offered for.
    Answer(u64, String, QuickReply),
    Draft(u64, String),
    Send(u64),
    /// Press Enter on a pasted reply, unless a prompt appeared meanwhile.
    Submit(u64),
    Read(u64),
    Open(u64),
    Detail(u64, Result<Detail, String>),
}

/// What the Inbox shows.
#[derive(Default)]
pub struct InboxState {
    pub selected: Option<u64>,
    pub entries: Vec<Entry>,
    /// The questions of the waiting sessions as they are drawn.
    pub questions: HashMap<u64, Question>,
    pub drafts: HashMap<u64, String>,
    pub detail: Option<(u64, Detail)>,
    /// The session and screen last answered, so one screen is answered once.
    answered: Option<(u64, String)>,
    /// The session whose pasted reply has not been sent yet.
    sending: Option<u64>,
    detail_read: Option<(u64, Instant)>,
}

fn index_of(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|pane| pane.snapshot.session.0 == session)
}

fn question_of(pane: &Pane) -> Question {
    let lines = pane.reading_lines();
    let start = lines.len().saturating_sub(STATUS_TAIL_ROWS);
    inbox_page::question(&lines[start..].join("\n"))
}

fn state_of(app: &App, pane: &Pane) -> Option<(State, u64)> {
    let clock = app.sidebar.clocks.get(&pane.snapshot.session.0);
    let state = match clock {
        Some(clock) if clock.state == State::Done => State::Done,
        _ => crate::app::sidebar::pane_state(pane),
    };
    let secs = clock.map_or(0, |c| c.since.elapsed().as_secs());
    Some((state, secs))
}

/// Reads the list and the questions again from the panes, and keeps a row selected.
pub(super) fn refresh(app: &mut App) {
    let mut entries = Vec::new();
    let mut questions = HashMap::new();
    for pane in &app.panes {
        if pane.kind.agent().is_none() || pane.mine.snooze.is_some() || pane.ended() {
            continue;
        }
        let Some((state, secs)) = state_of(app, pane) else {
            continue;
        };
        let needs = state == State::Needs;
        if !needs && state != State::Done {
            continue;
        }
        let session = pane.snapshot.session.0;
        if needs {
            questions.insert(session, question_of(pane));
        }
        entries.push(Entry {
            session,
            needs,
            secs,
        });
    }
    let entries = inbox_page::order(entries);
    let state = &mut app.pages.inbox;
    let listed = |id: u64| entries.iter().any(|e| e.session == id);
    if !state.selected.is_some_and(listed) {
        let next = state
            .selected
            .and_then(|gone| inbox_page::after(&state.entries, gone))
            .filter(|id| listed(*id));
        state.selected = next.or_else(|| entries.first().map(|e| e.session));
    }
    let stale = state
        .answered
        .as_ref()
        .is_some_and(|(id, screen)| questions.get(id).map(|q| &q.screen) != Some(screen));
    if stale {
        state.answered = None;
    }
    state.entries = entries;
    state.questions = questions;
}

fn read_detail(app: &mut App) -> Task<Msg> {
    let Some(session) = app.pages.inbox.selected else {
        return Task::none();
    };
    let fresh = app
        .pages
        .inbox
        .detail_read
        .is_some_and(|(id, at)| id == session && at.elapsed() < DETAIL_EVERY);
    if fresh {
        return Task::none();
    }
    app.pages.inbox.detail_read = Some((session, Instant::now()));
    let request = index_of(app, session)
        .and_then(|i| app.panes.get(i))
        .and_then(crate::app::session::request_for);
    let homes = app.locations.sessions.clone();
    if request.is_none() {
        return Task::none();
    }
    crate::work::perform(
        async move {
            let log = crate::chat_log::read_log(homes.as_ref(), request, None)?;
            let last = |role: &str| {
                log.turns
                    .iter()
                    .rev()
                    .find(|turn| turn.role == role && !turn.text.trim().is_empty())
                    .map(|turn| turn.text.trim().chars().take(600).collect::<String>())
            };
            Ok(Detail {
                asked: last("user"),
                reply: last("assistant"),
            })
        },
        move |result| Msg::Page(PageMsg::Inbox(InboxMsg::Detail(session, result))),
    )
}

pub(super) fn show(app: &mut App) -> Task<Msg> {
    app.pages.inbox.detail_read = None;
    refresh(app);
    read_detail(app)
}

pub(super) fn tick(app: &mut App) -> Task<Msg> {
    refresh(app);
    read_detail(app)
}

/// Marks a finished session as seen.
fn mark_read(app: &mut App, session: u64) {
    if let Some(clock) = app.sidebar.clocks.get_mut(&session) {
        if clock.state == State::Done {
            clock.state = State::Idle;
        }
    }
}

fn move_on(app: &mut App, session: u64) -> Task<Msg> {
    if app.pages.inbox.selected == Some(session) {
        app.pages.inbox.selected =
            inbox_page::after(&app.pages.inbox.entries, session).or(app.pages.inbox.selected);
    }
    refresh(app);
    read_detail(app)
}

fn answer(app: &mut App, session: u64, screen: String, reply: QuickReply) -> Task<Msg> {
    let still = index_of(app, session)
        .and_then(|i| app.panes.get(i))
        .filter(|pane| !pane.ended() && pane.kind.agent().is_some())
        .filter(|pane| crate::app::sidebar::pane_state(pane) == State::Needs)
        .map(|pane| (pane.snapshot.session, question_of(pane)))
        .filter(|(_, now)| {
            now.screen == screen
                && (now.replies.contains(&reply)
                    || crate::home_needs::quick_replies(&screen).contains(&reply))
        });
    let sent = Some((session, screen));
    if app.pages.inbox.answered == sent {
        return Task::none();
    }
    let Some((target, _)) = still else {
        app.status = CHANGED.to_string();
        refresh(app);
        return Task::none();
    };
    let bytes = reply.bytes();
    crate::app::when_done::typed(app, target, &bytes);
    app.send(Message::Input {
        session: target,
        bytes,
    });
    app.pages.inbox.answered = sent;
    move_on(app, session)
}

fn reply(app: &mut App, session: u64) -> Task<Msg> {
    if app.pages.inbox.sending.is_some() {
        return Task::none();
    }
    let text = app
        .pages
        .inbox
        .drafts
        .get(&session)
        .cloned()
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Task::none();
    }
    let Some(index) = index_of(app, session) else {
        app.status = "That session is gone.".to_string();
        return Task::none();
    };
    let Some(kind) = app
        .panes
        .get(index)
        .map(|pane| pane.kind)
        .filter(|kind| kind.agent().is_some())
    else {
        app.status = "Messages only go to agent sessions.".to_string();
        return Task::none();
    };
    if let Err(refusal) = crate::app::pr_watch::insert_into_pane(app, index, &text) {
        app.status = refusal;
        return Task::none();
    }
    app.pages.inbox.drafts.remove(&session);
    app.pages.inbox.sending = Some(session);
    let delay = submit_delay(kind);
    let later = crate::work::perform(
        async move {
            std::thread::sleep(delay);
            session
        },
        |session| Msg::Page(PageMsg::Inbox(InboxMsg::Submit(session))),
    );
    mark_read(app, session);
    Task::batch([later, move_on(app, session)])
}

fn submit(app: &mut App, session: u64) {
    if app.pages.inbox.sending.take() != Some(session) {
        return;
    }
    let Some(pane) = index_of(app, session).and_then(|i| app.panes.get(i)) else {
        return;
    };
    let target = pane.snapshot.session;
    match crate::app::pr_watch::refusal_of(pane) {
        Some(refusal) => app.status = refusal,
        None => app.send(Message::Input {
            session: target,
            bytes: SUBMIT.to_vec(),
        }),
    }
}

fn open(app: &mut App, session: u64) -> Task<Msg> {
    let Some(index) = index_of(app, session) else {
        return Task::none();
    };
    mark_read(app, session);
    let shown = super::super::update(app, Msg::Sessions(crate::app::sessions::SessionsMsg::Show));
    let focused = super::super::update(app, Msg::Focus(index));
    Task::batch([shown, focused])
}

pub(super) fn update(app: &mut App, message: InboxMsg) -> Task<Msg> {
    match message {
        InboxMsg::Select(session) => {
            app.pages.inbox.selected = Some(session);
            return read_detail(app);
        }
        InboxMsg::Answer(session, screen, choice) => return answer(app, session, screen, choice),
        InboxMsg::Draft(session, text) => {
            app.pages.inbox.drafts.insert(session, text);
        }
        InboxMsg::Send(session) => return reply(app, session),
        InboxMsg::Submit(session) => submit(app, session),
        InboxMsg::Read(session) => {
            mark_read(app, session);
            return move_on(app, session);
        }
        InboxMsg::Open(session) => return open(app, session),
        InboxMsg::Detail(session, result) => {
            if let Ok(detail) = result {
                app.pages.inbox.detail = Some((session, detail));
            }
        }
    }
    Task::none()
}

/// The Inbox's keys; a focused field keeps its own.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    if app.layout != Layout::Inbox
        || app.show_limits
        // Typing a name or a note in the sidebar sends every key here too; a digit must not answer an agent.
        || app.sidebar.care.renaming.is_some()
        || app.sidebar.care.dialog.is_some()
        || app.sidebar.project_care.dialog.is_some()
        || crate::app::team_board_keys::covered(app)
    {
        return None;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    if matches!(key, Key::Named(Named::Escape)) {
        return Some(super::super::update(app, Msg::SetLayout(Layout::Grid)));
    }
    let selected = app.pages.inbox.selected?;
    let needs = app.pages.inbox.questions.get(&selected);
    let message = match key.as_ref() {
        Key::Named(Named::ArrowUp) => InboxMsg::Select(inbox_page::step(
            &app.pages.inbox.entries,
            Some(selected),
            -1,
        )?),
        Key::Named(Named::ArrowDown) => InboxMsg::Select(inbox_page::step(
            &app.pages.inbox.entries,
            Some(selected),
            1,
        )?),
        Key::Named(Named::Enter) => {
            return Some(iced::widget::operation::focus(iced::widget::Id::new(
                REPLY_ID,
            )))
        }
        Key::Character("e" | "E") => InboxMsg::Read(selected),
        Key::Character("o" | "O") => InboxMsg::Open(selected),
        Key::Character(digit) => {
            let number: u32 = digit.parse().ok()?;
            let question = needs?;
            let choice = inbox_page::choice(question, number)?;
            InboxMsg::Answer(selected, question.screen.clone(), choice)
        }
        _ => return None,
    };
    Some(update(app, message))
}
