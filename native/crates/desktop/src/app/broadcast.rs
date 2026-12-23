//! "Send to several…": one message to many sessions. A session at its prompt gets it now, a working
//! one after its turn, and one that waits on an answer is skipped. Electron's rules.

use super::sidebar::SidebarMsg;
use super::{App, Msg};
use crate::frame::model::State;
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use iced::widget::text_editor;
use iced::Task;
use std::collections::{HashMap, HashSet};

pub const MESSAGE_ID: &str = "broadcast-message";
const MESSAGE_MAX: usize = 8000;
/// Clock ticks a waiting session must stay at its prompt before the message goes in.
const SETTLED_TICKS: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Now,
    Later,
    Skip,
}

pub fn plan_for(kind: Kind, state: State) -> Plan {
    match state {
        _ if kind == Kind::Shell => Plan::Skip,
        State::Working => Plan::Later,
        State::Needs | State::Exited => Plan::Skip,
        State::Idle | State::Done => Plan::Now,
    }
}

pub fn note_for(kind: Kind, state: State) -> &'static str {
    match state {
        _ if kind == Kind::Shell => "Terminal · skipped",
        State::Working => "Working · after it finishes",
        State::Needs => "Needs you · skipped",
        State::Exited => "Exited · skipped",
        State::Done => "Done",
        State::Idle => "Idle",
    }
}

/// One session as the dialog lists it.
#[derive(Debug, Clone)]
pub struct Target {
    pub session: u64,
    pub name: String,
    pub project_id: String,
    pub project: String,
    pub kind: Kind,
    pub state: State,
}

impl Target {
    pub fn plan(&self) -> Plan {
        plan_for(self.kind, self.state)
    }
}

/// A quick pick.
#[derive(Debug, Clone)]
pub enum Pick {
    Idle,
    Project(String),
    All,
}

pub fn ticked(targets: &[Target], pick: &Pick) -> HashSet<u64> {
    targets
        .iter()
        .filter(|t| match pick {
            Pick::Idle => t.plan() == Plan::Now,
            Pick::Project(id) => t.plan() != Plan::Skip && &t.project_id == id,
            Pick::All => t.plan() != Plan::Skip,
        })
        .map(|t| t.session)
        .collect()
}

#[derive(Debug)]
pub struct Dialog {
    pub message: text_editor::Content,
    pub picked: HashSet<u64>,
}

#[derive(Debug, Default)]
pub struct Broadcast {
    pub dialog: Option<Dialog>,
    /// Messages waiting for a working session's turn to end.
    pending: Vec<(u64, String)>,
    settled: HashMap<u64, u8>,
}

#[derive(Debug, Clone)]
pub enum BroadcastMsg {
    /// Open the dialog, with this session ticked.
    Open(Option<u64>),
    Edit(text_editor::Action),
    Toggle(u64, bool),
    Pick(Pick),
    Send,
    /// The Enter that follows the typed text.
    Submit(u64),
}

fn state_of(app: &App, i: usize) -> State {
    let pane = &app.panes[i];
    app.sidebar
        .clocks
        .get(&pane.snapshot.session.0)
        .map_or_else(|| super::sidebar::pane_state(pane), |clock| clock.state)
}

fn pane_of(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
}

/// The sessions the dialog offers: every one that is not snoozed.
pub fn targets(app: &App) -> Vec<Target> {
    let projects = super::sidebar::projects(app);
    super::sidebar::sessions(app)
        .into_iter()
        .filter_map(|session| {
            let pane = app.panes.get(session.pane)?;
            if pane.mine.snooze.is_some() {
                return None;
            }
            let project = projects.iter().find(|p| p.id == session.project);
            Some(Target {
                session: session.id,
                name: session.title,
                project_id: session.project,
                project: project.map_or_else(String::new, |p| p.name.clone()),
                kind: pane.kind,
                state: state_of(app, session.pane),
            })
        })
        .collect()
}

/// Types `text` through the guarded paste; Enter follows after the agent's paste delay.
fn deliver(app: &mut App, session: u64, text: &str) -> Result<Task<Msg>, String> {
    let index = pane_of(app, session).ok_or_else(|| crate::prompt_guard::GONE.to_owned())?;
    let kind = app.panes[index].kind;
    super::pr_watch::insert_into_pane(app, index, text)?;
    let delay = crate::chat::submit_delay(kind);
    Ok(crate::work::perform(
        async move {
            std::thread::sleep(delay);
            session
        },
        |session| Msg::Sidebar(SidebarMsg::Broadcast(BroadcastMsg::Submit(session))),
    ))
}

fn send(app: &mut App) -> Task<Msg> {
    let Some(dialog) = app.sidebar.broadcast.dialog.as_ref() else {
        return Task::none();
    };
    let text = dialog.message.text().trim().to_owned();
    let picked = dialog.picked.clone();
    let chosen: Vec<Target> = targets(app)
        .into_iter()
        .filter(|t| picked.contains(&t.session) && t.plan() != Plan::Skip)
        .collect();
    if text.is_empty() || chosen.is_empty() {
        return Task::none();
    }
    app.sidebar.broadcast.dialog = None;
    let mut tasks = Vec::new();
    let (mut sent, mut waiting) = (0, 0);
    let mut refused = None;
    for target in chosen {
        if target.plan() == Plan::Later {
            let pending = &mut app.sidebar.broadcast.pending;
            pending.retain(|(id, _)| *id != target.session);
            pending.push((target.session, text.clone()));
            waiting += 1;
            continue;
        }
        match deliver(app, target.session, &text) {
            Ok(task) => {
                tasks.push(task);
                sent += 1;
            }
            Err(why) => refused = Some(why),
        }
    }
    app.status = refused.unwrap_or_else(|| summary(sent, waiting));
    Task::batch(tasks)
}

fn summary(sent: usize, waiting: usize) -> String {
    let mut parts = Vec::new();
    if sent > 0 {
        let plural = if sent == 1 { "" } else { "s" };
        parts.push(format!("Sent to {sent} session{plural}."));
    }
    if waiting > 0 {
        parts.push(format!("{waiting} will get it when their turn ends."));
    }
    if parts.is_empty() {
        "Nothing was sent.".to_owned()
    } else {
        parts.join(" ")
    }
}

/// Sends the waiting messages whose session's turn has ended.
pub(super) fn tick(app: &mut App) -> Task<Msg> {
    let pending = std::mem::take(&mut app.sidebar.broadcast.pending);
    let mut tasks = Vec::new();
    let mut dropped = 0;
    for (session, text) in pending {
        let state = pane_of(app, session).map(|i| state_of(app, i));
        match state {
            None | Some(State::Exited) => {
                app.sidebar.broadcast.settled.remove(&session);
                dropped += 1;
                continue;
            }
            Some(State::Idle | State::Done) => {
                let ticks = app.sidebar.broadcast.settled.entry(session).or_insert(0);
                *ticks = ticks.saturating_add(1);
                if *ticks >= SETTLED_TICKS {
                    app.sidebar.broadcast.settled.remove(&session);
                    match deliver(app, session, &text) {
                        Ok(task) => tasks.push(task),
                        Err(why) => app.status = why,
                    }
                    continue;
                }
            }
            Some(State::Working | State::Needs) => {
                app.sidebar.broadcast.settled.remove(&session);
            }
        }
        app.sidebar.broadcast.pending.push((session, text));
    }
    if dropped > 0 {
        let plural = if dropped == 1 { "" } else { "s" };
        app.status = format!("{dropped} waiting message{plural} not sent: the session closed.");
    }
    Task::batch(tasks)
}

pub(super) fn update(app: &mut App, msg: BroadcastMsg) -> Task<Msg> {
    match msg {
        BroadcastMsg::Open(first) => {
            let targets = targets(app);
            if targets.is_empty() {
                app.status = "There are no sessions to send to.".to_owned();
                return Task::none();
            }
            let picked = first
                .filter(|id| {
                    targets
                        .iter()
                        .any(|t| t.session == *id && t.plan() != Plan::Skip)
                })
                .into_iter()
                .collect();
            app.sidebar.broadcast.dialog = Some(Dialog {
                message: text_editor::Content::new(),
                picked,
            });
            return iced::widget::operation::focus(MESSAGE_ID);
        }
        BroadcastMsg::Edit(action) => {
            if let Some(dialog) = app.sidebar.broadcast.dialog.as_mut() {
                let mut message = dialog.message.clone();
                message.perform(action);
                if message.text().chars().count() <= MESSAGE_MAX {
                    dialog.message = message;
                }
            }
        }
        BroadcastMsg::Toggle(session, on) => {
            if let Some(dialog) = app.sidebar.broadcast.dialog.as_mut() {
                if on {
                    dialog.picked.insert(session);
                } else {
                    dialog.picked.remove(&session);
                }
            }
        }
        BroadcastMsg::Pick(pick) => {
            let targets = targets(app);
            if let Some(dialog) = app.sidebar.broadcast.dialog.as_mut() {
                dialog.picked = ticked(&targets, &pick);
            }
        }
        BroadcastMsg::Send => return send(app),
        BroadcastMsg::Submit(session) => {
            if let Some(i) = pane_of(app, session) {
                // A prompt can appear between typing and this Enter, which would approve it.
                match super::pr_watch::refusal_of(&app.panes[i]) {
                    Some(why) => app.status = why,
                    None => super::chat::submit(app, SessionId(session)),
                }
            }
        }
    }
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_that_waits_for_an_answer_is_never_sent_to() {
        assert_eq!(plan_for(Kind::Claude, State::Needs), Plan::Skip);
        assert_eq!(plan_for(Kind::Shell, State::Idle), Plan::Skip);
        assert_eq!(plan_for(Kind::Claude, State::Exited), Plan::Skip);
        assert_eq!(plan_for(Kind::Codex, State::Working), Plan::Later);
    }
}
