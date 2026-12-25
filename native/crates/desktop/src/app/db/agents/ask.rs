//! The questions the person answers: may this session read a connection, and will they run a query that waits.

use super::{
    message, proceed, reply_to_agent as answer, AgentMsg, Call, Connection, DbAgents, ARM_AFTER,
    HELD,
};
use crate::app::db::beside;
use crate::app::{App, Msg};
use crate::settings::DbGrant;
use dawsha_core::ids::SessionId;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;
use std::time::Instant;

const ASKS_PER_PANE: usize = 3;
const STILL_ASKING: &str =
    "The person has not answered yet. Nothing was read. Call again in a while.";
const TOO_MANY: &str = "Too many questions are waiting for the person. Wait for an answer first.";
const NOT_NOW: &str =
    "The person did not let this session read it this time. Ask again only if they tell you to.";
const MOVED: &str = "The connection changed. Nothing was read. Call again.";

/// A connection a session was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub session: SessionId,
    pub connection: String,
    pub name: String,
}

#[derive(Debug)]
pub(super) struct Ask {
    id: u64,
    connection: Connection,
    call: Box<Call>,
    since: Instant,
}

/// The one question on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// "Claude asks to read Shop". `project` is the folder "Always" would be kept for.
    Read {
        id: u64,
        agent: &'static str,
        connection: String,
        session: SessionId,
        project: Option<String>,
        more: usize,
    },
    /// A query that waits for the person to press Run.
    Run {
        id: u64,
        agent: &'static str,
        connection: String,
        title: String,
        changes: bool,
        more: usize,
    },
}

impl DbAgents {
    /// What the sessions were refused, for the MCP page.
    pub fn refused(&self) -> Vec<Refused> {
        let mut all: Vec<Refused> = self
            .denied
            .iter()
            .map(|((session, connection), name)| Refused {
                session: *session,
                connection: connection.clone(),
                name: name.clone(),
            })
            .collect();
        all.sort_by(|a, b| (a.session.0, &a.name).cmp(&(b.session.0, &b.name)));
        all
    }

    /// Lets a refused session be asked about the connection again.
    pub fn ask_again(&mut self, session: SessionId, connection: &str) {
        self.denied.remove(&(session, connection.to_string()));
    }

    /// Takes back what live sessions were allowed for a connection.
    pub fn take_back(&mut self, connection: &str) {
        self.granted.retain(|(_, of)| of != connection);
    }

    /// The oldest question, the ones about reading first.
    pub fn question(&self) -> Option<Question> {
        let waiting = self.asks.len() + self.waiting().count();
        let more = waiting.saturating_sub(1);
        if let Some(ask) = self.asks.first() {
            let folder = std::path::Path::new(&ask.call.folder);
            return Some(Question::Read {
                id: ask.id,
                agent: ask.call.agent,
                connection: ask.connection.name.clone(),
                session: ask.call.session,
                project: folder
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
                more,
            });
        }
        self.waiting().next().map(|(watch, changes)| Question::Run {
            id: watch.id,
            agent: watch.agent,
            connection: watch.connection.name.clone(),
            title: watch.title.clone(),
            changes,
            more,
        })
    }
}

/// Whether this session may read the connection now.
pub(super) fn allowed(app: &App, session: SessionId, folder: &str, connection: &str) -> bool {
    app.db
        .agents
        .granted
        .contains(&(session, connection.to_string()))
        || app.settings.db_grants.iter().any(|grant| {
            grant.connection == connection && crate::recent::same(&grant.project, folder)
        })
}

pub(super) fn sessions(state: &DbAgents) -> impl Iterator<Item = SessionId> + '_ {
    state.asks.iter().map(|ask| ask.call.session)
}

fn front(state: &mut DbAgents) {
    let first = state.asks.first().map(|ask| ask.id);
    if first != state.front.map(|(id, _)| id) {
        state.front = first.map(|id| (id, Instant::now()));
    }
    state.revision += 1;
}

/// Puts the question to the person. Nothing is read until they answer.
pub(super) fn ask(app: &mut App, mut call: Box<Call>, connection: Connection) -> Task<Msg> {
    let session = call.session;
    let same = |ask: &Ask| ask.call.session == session && ask.connection.id == connection.id;
    if let Some(at) = app.db.agents.asks.iter().position(same) {
        let old = app.db.agents.asks[at].call.reply.take();
        answer(app, old, Err(STILL_ASKING.into()));
        app.db.agents.asks[at].call = call;
        app.db.agents.asks[at].since = Instant::now();
        return Task::none();
    }
    if sessions(&app.db.agents).filter(|of| *of == session).count() >= ASKS_PER_PANE {
        answer(app, call.reply.take(), Err(TOO_MANY.into()));
        return Task::none();
    }
    let id = app.db.agents.number();
    app.db.agents.asks.push(Ask {
        id,
        connection,
        call,
        since: Instant::now(),
    });
    front(&mut app.db.agents);
    super::mark_waiting(app);
    Task::batch([beside::open(app, false), attention(app)])
}

fn attention(app: &App) -> Task<Msg> {
    match app.main_window {
        Some(window) => iced::window::request_user_attention(
            window,
            Some(iced::window::UserAttention::Informational),
        ),
        None => Task::none(),
    }
}

fn take(app: &mut App, id: u64) -> Option<Ask> {
    let at = app.db.agents.asks.iter().position(|ask| ask.id == id)?;
    let ask = app.db.agents.asks.remove(at);
    front(&mut app.db.agents);
    Some(ask)
}

fn remember(app: &mut App, ask: &Ask) {
    if ask.call.folder.is_empty() {
        return;
    }
    let grant = DbGrant {
        connection: ask.connection.id.clone(),
        name: ask.connection.name.clone(),
        project: ask.call.folder.clone(),
    };
    crate::app::prefs::change_settings(app, |settings| {
        if !settings.db_grants.contains(&grant) {
            settings.db_grants.push(grant);
        }
    });
}

pub(super) fn allow(app: &mut App, id: u64, always: bool) -> Task<Msg> {
    let armed = app
        .db
        .agents
        .front
        .is_some_and(|(front, since)| front == id && since.elapsed() >= ARM_AFTER);
    if !armed {
        return Task::none();
    }
    let Some(ask) = take(app, id) else {
        return Task::none();
    };
    if always {
        remember(app, &ask);
    }
    app.db
        .agents
        .granted
        .insert((ask.call.session, ask.connection.id.clone()));
    // A call that already gave up is only granted; the agent calls again.
    if ask.call.reply.is_some() {
        proceed(app, ask.call, ask.connection)
    } else {
        Task::none()
    }
}

pub(super) fn deny(app: &mut App, id: u64) -> Task<Msg> {
    let Some(mut ask) = take(app, id) else {
        return Task::none();
    };
    app.db.agents.denied.insert(
        (ask.call.session, ask.connection.id.clone()),
        ask.connection.name.clone(),
    );
    answer(app, ask.call.reply.take(), Err(super::DENIED.into()));
    Task::none()
}

/// A connection was removed or now points elsewhere: nothing said about it before still holds.
pub(crate) fn forget_connection(app: &mut App, connection: &str) {
    crate::app::prefs::change_settings(app, |settings| {
        settings
            .db_grants
            .retain(|grant| grant.connection != connection);
    });
    let state = &mut app.db.agents;
    state.take_back(connection);
    state.denied.retain(|(_, of), _| of != connection);
    let (gone, kept): (Vec<Ask>, Vec<Ask>) = std::mem::take(&mut state.asks)
        .into_iter()
        .partition(|ask| ask.connection.id == connection);
    state.asks = kept;
    front(state);
    for mut ask in gone {
        answer(app, ask.call.reply.take(), Err(MOVED.into()));
    }
}

/// Escape on the card that has the keyboard refuses this once. No key allows, and any other key gives the keyboard
/// back to whatever the person types in.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let id = app.db.agents.keys?;
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if matches!(
        key,
        Key::Named(Named::Shift | Named::Control | Named::Alt | Named::Super)
    ) {
        return None;
    }
    app.db.agents.keys = None;
    let front = matches!(app.db.agents.question(), Some(Question::Read { id: at, .. }) if at == id);
    let elsewhere = app.dialog_open() || app.show_settings || app.keyboard.wants_all_keys();
    if *key != Key::Named(Named::Escape) || !front || elsewhere || !modifiers.is_empty() {
        return None;
    }
    if let Some(mut ask) = take(app, id) {
        answer(app, ask.call.reply.take(), Err(NOT_NOW.into()));
    }
    Some(Task::none())
}

pub(super) fn tick(app: &mut App) -> Task<Msg> {
    let late: Vec<_> = app
        .db
        .agents
        .asks
        .iter_mut()
        .filter(|ask| ask.since.elapsed() >= HELD)
        .filter_map(|ask| ask.call.reply.take())
        .collect();
    for reply in late {
        answer(app, Some(reply), Err(STILL_ASKING.into()));
    }
    Task::none()
}

pub(super) fn pane_gone(app: &mut App, session: SessionId) {
    let (gone, kept): (Vec<Ask>, Vec<Ask>) = std::mem::take(&mut app.db.agents.asks)
        .into_iter()
        .partition(|ask| ask.call.session == session);
    app.db.agents.asks = kept;
    for mut ask in gone {
        answer(app, ask.call.reply.take(), Err(super::GONE.into()));
    }
    front(&mut app.db.agents);
}

/// The words of the answers, for the strip and the card.
impl Question {
    pub(crate) fn answer(&self, choice: fn(u64) -> AgentMsg) -> Msg {
        let (Self::Read { id, .. } | Self::Run { id, .. }) = self;
        message(choice(*id))
    }
}
