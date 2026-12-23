//! Keeps the chats across restarts and puts a saved one back when its agent's pane returns.

use super::{App, Msg};
use crate::chat::Stretch;
use crate::chat_log::{read_log, LogRead};
use crate::chat_saved::{self, Leg, Relay, Saved, Sent, BOXES_MAX, RELAYS_MAX};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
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
    let Some(saved) = app.chat.memory.saved.clone() else {
        return Task::none();
    };
    app.chat.hydrated = true;
    if let Some(held) = saved.boxes.iter().find(|b| b.conversation == conversation) {
        let history = app.chat.compose.history.entry(session).or_default();
        if history.is_empty() {
            history.clone_from(&held.history);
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
        });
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
        })
    });
    Some(Relay {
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
        if history.is_none() && effort.is_none() {
            continue;
        }
        saved.boxes.retain(|b| b.conversation != conversation);
        saved.boxes.push(Sent {
            conversation,
            history: history.unwrap_or_default(),
            effort,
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

/// The agents that joined the relay chat `pane` is part of, in the order they did; empty for any other pane.
pub(crate) fn relay_agents(app: &App, pane: &crate::pane::Pane) -> Vec<Kind> {
    let session = pane.snapshot.session;
    let live = app.chat.sessions().into_iter().find_map(|owner| {
        let stretches = &app.chat.of(owner)?.stretches;
        let ours = stretches.iter().any(|stretch| stretch.session == session);
        (ours && stretches.len() > 1).then(|| {
            stretches
                .iter()
                .map(|stretch| stretch.kind)
                .collect::<Vec<_>>()
        })
    });
    let kept = || {
        let conversation = pane.agent_session.as_deref()?;
        let relays = &app.chat.memory.saved.as_ref()?.relays;
        let relay = relays.iter().find(|relay| {
            relay
                .legs
                .iter()
                .any(|leg| leg.conversation == conversation)
        })?;
        Some(
            relay
                .legs
                .iter()
                .filter_map(|leg| kind_of(&leg.agent))
                .collect(),
        )
    };
    let mut joined: Vec<Kind> = Vec::new();
    for kind in live.or_else(kept).unwrap_or_default() {
        if !joined.contains(&kind) {
            joined.push(kind);
        }
    }
    joined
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
