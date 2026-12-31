//! Keeps the chats across restarts and puts a saved one back when its agent's pane returns.

use super::{position, App, Msg};
use crate::chat::Stretch;
use crate::chat_log::{read_log, LogRead};
use crate::chat_saved::{self, Leg, Relay, Saved, Sent, BOXES_MAX, RELAYS_MAX};
use crate::model_list::{as_set, full_name, Choice};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_models::{local_address, start_args, Local, Maker, Model, Server};
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SAVE_EVERY: Duration = Duration::from_secs(3);
/// Stand-ins for agents of a saved chat whose pane is not open.
const AWAY: u64 = u64::MAX;

#[derive(Debug, Default)]
pub struct Memory {
    read: bool,
    /// None while there is no file to keep, or one that must be left alone.
    saved: Option<Saved>,
    written: String,
    save_at: Option<Instant>,
    /// The conversation and folder of each stand-in.
    away: HashMap<SessionId, (String, String)>,
}

fn file(app: &App) -> Option<PathBuf> {
    app.settings_file
        .as_ref()
        .map(|settings| settings.with_file_name("chats.json"))
}

pub(super) fn ensure_read(app: &mut App) {
    if app.chat.memory.read {
        return;
    }
    let Some(file) = file(app) else {
        return;
    };
    app.chat.memory.read = true;
    let saved = chat_saved::load(&file);
    app.chat.memory.written = saved.as_ref().map(chat_saved::encode).unwrap_or_default();
    app.chat.memory.saved = saved;
}

fn kind_of(agent: &str) -> Option<Kind> {
    [Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .find(|kind| kind.agent() == Some(agent))
}

fn log_agent(kind: Kind) -> LogAgent {
    match kind {
        Kind::Codex => LogAgent::Codex,
        Kind::Antigravity => LogAgent::Agy,
        Kind::Claude | Kind::Shell => LogAgent::Claude,
    }
}

/// The conversation and folder of the agent in `session`, live or away.
fn identity(app: &App, session: SessionId) -> Option<(String, String)> {
    if let Some(found) = app.chat.memory.away.get(&session) {
        return Some(found.clone());
    }
    let pane = app.panes.iter().find(|p| p.snapshot.session == session)?;
    Some((
        pane.agent_session.clone()?,
        pane.launch.as_ref()?.cwd.clone(),
    ))
}

/// Gives the chat of `session` what was kept for its conversation, once the agent has named it.
pub(super) fn hydrate(app: &mut App, session: SessionId) -> Task<Msg> {
    if app.chat.hydrated {
        return Task::none();
    }
    ensure_read(app);
    let Some((conversation, _)) = identity(app, session) else {
        return Task::none();
    };
    if let Err(error) = super::chat_park::migrate_waiting(app, session, &conversation) {
        app.chat.error = Some(error);
    }
    let Some(saved) = app.chat.memory.saved.clone() else {
        return Task::none();
    };
    app.chat.hydrated = true;
    if let Some(held) = saved.boxes.iter().find(|b| b.conversation == conversation) {
        let history = app.chat.compose.history.entry(session).or_default();
        if history.is_empty() {
            history.clone_from(&held.history);
        }
        if let Some(model) = &held.model {
            let choice = choice_of(model, held.effort.clone());
            mark_local(app, session, &choice);
            app.chat.running.entry(session).or_insert(choice);
        }
        if let Some(effort) = &held.effort {
            app.chat.compose.effort.insert(session, effort.clone());
        }
    }
    let relay = saved.relays.into_iter().find(|relay| {
        relay
            .legs
            .last()
            .is_some_and(|leg| leg.conversation == conversation)
    });
    match relay {
        Some(relay) if app.chat.stretches.len() == 1 => restore(app, session, relay),
        _ => Task::none(),
    }
}

const MAKERS: [(&str, Maker); 3] = [
    ("claude", Maker::Claude),
    ("codex", Maker::Codex),
    ("agy", Maker::Antigravity),
];
/// A local model is kept with its server's address, so its chat never comes back on a paid one.
const SERVERS: [(&str, Server); 2] = [("lmstudio", Server::LmStudio), ("ollama", Server::Ollama)];

fn stored(model: &Model) -> [String; 3] {
    if let Some(local) = &model.local {
        let server = SERVERS.iter().find(|(_, server)| *server == local.server);
        let word = server.map_or("lmstudio", |(word, _)| word);
        let maker = format!("{word} {}", local.address);
        return [maker, model.id.clone(), model.name.clone()];
    }
    let maker = MAKERS
        .iter()
        .find(|(_, maker)| *maker == model.maker)
        .map_or("claude", |(word, _)| word);
    [maker.into(), model.id.clone(), model.name.clone()]
}

fn choice_of([maker, id, name]: &[String; 3], effort: Option<String>) -> Choice {
    let local = maker.split_once(' ').and_then(|(word, address)| {
        let (_, server) = SERVERS.iter().find(|(known, _)| *known == word)?;
        Some(Local {
            server: *server,
            address: local_address(address).ok().filter(|a| !a.is_empty())?,
            loaded: None,
            largest: None,
        })
    });
    let maker = MAKERS
        .iter()
        .find(|(word, _)| word == maker)
        .map_or(Maker::Claude, |(_, maker)| *maker);
    let mut model = as_set(if local.is_some() { Maker::Local } else { maker });
    model.local = local;
    model.id.clone_from(id);
    model.name.clone_from(name);
    Choice { model, effort }
}

fn mark_local(app: &mut App, session: SessionId, choice: &Choice) {
    if let Some(at) = position(app, session) {
        app.panes[at].local = choice.model.maker == Maker::Local;
    }
}

/// The local model a conversation was on, when it was on one.
fn local_model(app: &App, conversation: &str) -> Option<Model> {
    let saved = app.chat.memory.saved.as_ref()?;
    let boxes = saved
        .boxes
        .iter()
        .filter(|held| held.conversation == conversation)
        .filter_map(|held| held.model.as_ref());
    let legs = saved.relays.iter().flat_map(|relay| &relay.legs);
    let legs = legs
        .filter(|leg| leg.conversation == conversation)
        .filter_map(|leg| leg.model.as_ref());
    boxes
        .chain(legs)
        .map(|held| choice_of(held, None).model)
        .find(|model| model.local.is_some())
}

/// Puts a resumed conversation that was on a local model back on it; Codex alone would use its own paid one.
pub(super) fn keep_local(app: &mut App, extra: &mut Vec<String>) {
    let [first, conversation, ..] = extra.as_slice() else {
        return;
    };
    if first != "resume" || extra.iter().any(|arg| arg == "-m") {
        return;
    }
    let conversation = conversation.clone();
    ensure_read(app);
    if let Some(model) = local_model(app, &conversation) {
        let after = start_args(&model, None, None);
        extra.splice(2..2, after);
    }
}

/// Keeps the model picked for this chat as its project's last one.
pub(super) fn remember_model(app: &mut App, model: &Model) {
    let folder = app
        .chat
        .active_session()
        .and_then(|session| position(app, session))
        .and_then(|at| app.panes[at].launch.as_ref())
        .map(|launch| launch.cwd.clone());
    if let Some(folder) = folder {
        remember_in(app, &folder, model);
    }
}

pub(super) fn remember_in(app: &mut App, folder: &str, model: &Model) {
    ensure_read(app);
    let Some(saved) = app.chat.memory.saved.as_mut() else {
        return;
    };
    saved.last.retain(|(held, _)| held != folder);
    saved.last.push((folder.to_string(), stored(model)));
    let extra = saved.last.len().saturating_sub(RELAYS_MAX);
    saved.last.drain(..extra);
    // The next tick writes it.
    app.chat.memory.written.clear();
}

/// The model last picked in `folder`.
pub(super) fn last_model(app: &mut App, folder: &str) -> Option<Model> {
    ensure_read(app);
    let saved = app.chat.memory.saved.as_ref()?;
    let (_, model) = saved.last.iter().find(|(held, _)| held == folder)?;
    Some(choice_of(model, None).model)
}

/// Opens the chat of a returning agent that had others with it, and finds the others as their panes come back.
pub(super) fn revive(app: &mut App) -> Task<Msg> {
    let mut tasks = Vec::new();
    let waiting: Vec<SessionId> = {
        let Some(saved) = app.chat.memory.saved.as_ref() else {
            return Task::none();
        };
        app.panes
            .iter()
            .filter(|pane| app.chat.of(pane.snapshot.session).is_none() && !pane.member)
            .filter(|pane| {
                let id = pane.agent_session.as_deref();
                id.is_some()
                    && saved
                        .relays
                        .iter()
                        .any(|relay| relay.legs.last().map(|leg| leg.conversation.as_str()) == id)
            })
            .map(|pane| pane.snapshot.session)
            .collect()
    };
    let local: Vec<usize> = (0..app.panes.len())
        .filter(|&at| app.panes[at].kind == Kind::Codex && !app.panes[at].local)
        .filter(|&at| {
            let id = app.panes[at].agent_session.as_deref();
            id.is_some_and(|id| local_model(app, id).is_some())
        })
        .collect();
    for at in local {
        app.panes[at].local = true;
    }
    for session in waiting {
        let Some(kind) = position(app, session).map(|at| app.panes[at].kind) else {
            continue;
        };
        app.chat.ensure(session).start(session, kind);
        let before = app.chat.selected();
        app.chat.select(Some(session));
        tasks.push(super::chat_panes::tagged(session, hydrate(app, session)));
        app.chat.select(before);
    }
    let found: Vec<(SessionId, SessionId)> = app
        .chat
        .memory
        .away
        .iter()
        .filter_map(|(away, (conversation, _))| {
            let pane = app
                .panes
                .iter()
                .find(|p| p.agent_session.as_deref() == Some(conversation.as_str()))?;
            Some((*away, pane.snapshot.session))
        })
        .collect();
    for (away, live) in found {
        app.chat.memory.away.remove(&away);
        super::chat_switch::renamed(app, away, live);
    }
    Task::batch(tasks)
}

fn restore(app: &mut App, session: SessionId, relay: Relay) -> Task<Msg> {
    let Some(active) = app.chat.stretches.pop() else {
        return Task::none();
    };
    let mut reads = Vec::new();
    let last = relay.legs.len() - 1;
    for (place, leg) in relay.legs.iter().enumerate() {
        let Some(kind) = kind_of(&leg.agent) else {
            continue;
        };
        let live = app
            .panes
            .iter()
            .find(|p| p.agent_session.as_deref() == Some(leg.conversation.as_str()))
            .map(|p| p.snapshot.session);
        let owner = match live {
            _ if place == last => session,
            Some(owner) => owner,
            None => {
                let owner = SessionId(AWAY - app.chat.memory.away.len() as u64);
                let identity = (leg.conversation.clone(), leg.folder.clone());
                app.chat.memory.away.insert(owner, identity);
                owner
            }
        };
        app.chat.seen.insert(owner, leg.seen);
        let model = leg.model.as_ref().map(|held| choice_of(held, None));
        if let Some(choice) = &model {
            mark_local(app, owner, choice);
            app.chat.running.insert(owner, choice.clone());
        }
        let turns = if place == last {
            active.turns.clone()
        } else {
            let request = LogRequest {
                agent: log_agent(kind),
                session_id: Some(leg.conversation.clone()),
                folder: leg.folder.clone(),
                version: None,
            };
            let homes = app.locations.sessions.clone();
            let at = app.chat.stretches.len();
            let part = leg.part;
            reads.push(crate::work::perform(
                async move { read_log(homes.as_ref(), Some(request), part) },
                move |result| Msg::ChatStretch(at, result),
            ));
            Vec::new()
        };
        app.chat.stretches.push(Stretch {
            session: owner,
            kind,
            part: leg.part,
            turns,
            divider: leg.divider.clone(),
            model: leg
                .shown
                .clone()
                .or_else(|| model.map(|choice| full_name(&choice.model))),
        });
    }
    if let Some(title) = &relay.title {
        let members: Vec<SessionId> = app.chat.stretches.iter().map(|s| s.session).collect();
        for member in members {
            if let Some(at) = position(app, member) {
                app.panes[at].chat_title = Some(title.clone());
            }
        }
    }
    app.chat.relay_id = Some(relay.id);
    app.chat.loaded_at = None;
    Task::batch(reads)
}

pub(super) fn stretch_read(app: &mut App, place: usize, result: Result<LogRead, String>) {
    match result {
        Ok(read) => {
            let Some(stretch) = app.chat.stretches.get_mut(place) else {
                return;
            };
            stretch.turns = read.turns;
            for turn in &mut stretch.turns {
                turn.image_data.clear();
            }
            let chat = &mut *app.chat;
            chat.view.parse(&chat.stretches);
        }
        Err(error) => app.chat.error = Some(error),
    }
}

fn relay_of(app: &App, session: SessionId) -> Option<Relay> {
    let chat = app.chat.of(session)?;
    if chat.stretches.len() < 2 {
        return None;
    }
    let legs = chat.stretches.iter().map(|stretch| {
        let (conversation, folder) = identity(app, stretch.session)?;
        Some(Leg {
            agent: stretch.kind.agent()?.to_string(),
            conversation,
            folder,
            part: stretch.part,
            divider: stretch.divider.clone(),
            seen: chat.seen.get(&stretch.session).copied().unwrap_or(0),
            model: chat.running.get(&stretch.session).map(|c| stored(&c.model)),
            shown: stretch.model.clone(),
        })
    });
    let title = position(app, session).and_then(|at| app.panes[at].chat_title.clone());
    Some(Relay {
        title,
        id: chat.relay_id.clone()?,
        legs: legs.collect::<Option<Vec<_>>>()?,
    })
}

fn gathered(app: &App, mut saved: Saved) -> Saved {
    for session in app.chat.sessions() {
        if let Some(relay) = relay_of(app, session) {
            let last = relay.legs.last().map(|leg| leg.conversation.clone());
            saved.relays.retain(|held| {
                held.id != relay.id && held.legs.last().map(|leg| leg.conversation.clone()) != last
            });
            saved.relays.push(relay);
        }
        let Some((conversation, _)) = identity(app, session) else {
            continue;
        };
        let Some(chat) = app.chat.of(session).filter(|chat| chat.hydrated) else {
            continue;
        };
        let history = chat.compose.history.get(&session).cloned();
        let effort = chat.compose.effort.get(&session).cloned();
        let model = chat.running.get(&session).map(|c| stored(&c.model));
        if history.is_none() && effort.is_none() && model.is_none() {
            continue;
        }
        saved.boxes.retain(|b| b.conversation != conversation);
        saved.boxes.push(Sent {
            conversation,
            history: history.unwrap_or_default(),
            effort,
            model,
        });
    }
    let extra = saved.relays.len().saturating_sub(RELAYS_MAX);
    saved.relays.drain(..extra);
    let extra = saved.boxes.len().saturating_sub(BOXES_MAX);
    saved.boxes.drain(..extra);
    saved
}

/// The conversations that a kept relay went on from, when its newest one is among `listed`: resuming that one brings
/// the whole chat back.
pub(super) fn earlier_legs(app: &App, listed: &HashSet<&str>) -> HashSet<String> {
    let Some(saved) = app.chat.memory.saved.as_ref() else {
        return HashSet::new();
    };
    let whole = saved.relays.iter().filter_map(|relay| {
        let (last, earlier) = relay.legs.split_last()?;
        listed
            .contains(last.conversation.as_str())
            .then_some((last, earlier))
    });
    whole
        .flat_map(|(last, earlier)| {
            earlier
                .iter()
                .filter(|leg| leg.conversation != last.conversation)
                .map(|leg| leg.conversation.clone())
        })
        .collect()
}

/// Writes what changed, a few seconds apart.
pub(super) fn tick(app: &mut App, now: Instant) {
    if app.chat.memory.save_at.is_some_and(|at| now < at) {
        return;
    }
    app.chat.memory.save_at = Some(now + SAVE_EVERY);
    ensure_read(app);
    let (Some(file), Some(held)) = (file(app), app.chat.memory.saved.clone()) else {
        return;
    };
    let saved = gathered(app, held);
    let text = chat_saved::encode(&saved);
    if text == app.chat.memory.written {
        return;
    }
    match dawsha_store::write_atomic(&file, text.as_bytes()) {
        Ok(()) => {
            app.chat.memory.written = text;
            app.chat.memory.saved = Some(saved);
        }
        Err(error) => app.status = format!("Could not save the chats: {error}"),
    }
}
