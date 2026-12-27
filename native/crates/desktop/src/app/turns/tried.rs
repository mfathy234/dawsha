//! "Tried in the app": the switch per project, what the agent shows and what the person answers.

use super::checks::project_of;
use super::{folder_of, say, sidebar, TurnMsg};
use crate::app::prefs::change_settings;
use crate::app::{position, App, Msg};
use crate::tried::{self, Tried};
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::path::Path;
use std::sync::mpsc::Sender;

const ASK: &str = "Open the app and try what you changed in this session. Take a picture of each result and add it with checks_show. Stop only programs you started yourself, by their process id, never by name or port.";
const OFF: &str = "Pictures are off for this project. The person can turn them on in the Checks tab of In this chat.";
/// What a session is told when it starts in a project with pictures on.
const TOLD: &str = "The person turned on pictures of the work for this project. After you change something a person can see, open the app with the browser tools you have, try each thing you changed, take a picture of the result and add it with checks_show. When you can, take a picture before the change too. Say so when something did not work. If you cannot open the app, tell the person instead of guessing. Stop only programs you started yourself, by their process id, never by name or port.";

/// What happens on the card and in its dialog.
#[derive(Debug, Clone)]
pub enum TriedMsg {
    /// Switch it for a project, by the project's id.
    On(String, bool),
    /// Ask the agent to try the app now.
    Ask(SessionId),
    /// Send everything that did not work to the agent.
    Send(SessionId),
    Open(Option<(SessionId, String)>),
    Note(String),
    Right,
    /// Send what the person wrote about the open one.
    Back,
    Read(SessionId, Box<Result<Tried, String>>, Sender<Reply>),
}

/// The project of a session as its id and name, when pictures can be used there.
pub fn place(app: &App, session: SessionId) -> Option<(String, String)> {
    let id = project_of(app, session)?;
    let name = sidebar::projects(app)
        .into_iter()
        .find(|project| project.id == id)?
        .name;
    Some((id, name))
}

fn on(app: &App, session: SessionId) -> bool {
    project_of(app, session).is_some_and(|project| app.settings.tried_projects.contains(&project))
}

/// What to tell a session that starts.
pub(in crate::app) fn told(app: &App, session: SessionId) -> Option<&'static str> {
    on(app, session).then_some(TOLD)
}

/// Reads what the session's own agent asks to show. The answer goes out once its pictures are read.
pub(in crate::app) fn show(
    app: &App,
    session: SessionId,
    words: &str,
    reply: &Sender<Reply>,
) -> Result<Task<Msg>, String> {
    if !on(app, session) {
        return Err(OFF.into());
    }
    let folder = folder_of(app, session).ok_or("Pictures cannot be read from this folder.")?;
    let asked = tried::asked(words)?;
    let at = chrono::Utc::now().timestamp_millis();
    let reply = reply.clone();
    Ok(crate::work::perform(
        async move { tried::read(asked, Path::new(&folder), &std::env::temp_dir(), at) },
        move |result| {
            Msg::Turn(TurnMsg::Tried(TriedMsg::Read(
                session,
                Box::new(result),
                reply.clone(),
            )))
        },
    ))
}

/// Keeps a read picture, unless its pane or the switch has gone meanwhile.
fn keep(app: &mut App, session: SessionId, tried: Tried) -> Result<serde_json::Value, String> {
    if !app.settings.session_tools.checks || !on(app, session) {
        return Err(OFF.into());
    }
    if position(app, session).is_none() {
        return Err("This session has closed.".into());
    }
    let live: Vec<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.turns.tries.keep(&live);
    app.turns.tries.add(session, tried);
    Ok(serde_json::json!({ "shown": true }))
}

/// Types `words` at the agent; false when it cannot take them now.
fn tell(app: &mut App, session: SessionId, words: &str) -> Option<Task<Msg>> {
    let task = say(app, session, words);
    if task.is_none() {
        app.status = "The agent cannot take a message right now.".into();
    }
    task
}

pub(super) fn update(app: &mut App, message: TriedMsg) -> Task<Msg> {
    match message {
        TriedMsg::On(project, on) => change_settings(app, move |settings| {
            if on {
                settings.tried_projects.insert(project.clone());
            } else {
                settings.tried_projects.remove(&project);
            }
        }),
        TriedMsg::Ask(session) => return tell(app, session, ASK).unwrap_or_else(Task::none),
        TriedMsg::Send(session) => {
            let Some(words) = tried::failures(app.turns.tries.of(session)) else {
                return Task::none();
            };
            if let Some(task) = tell(app, session, &words) {
                app.turns.tries.sent.insert(session);
                return task;
            }
        }
        TriedMsg::Open(which) => {
            app.turns.tries.open = which;
            app.turns.tries.note.clear();
        }
        TriedMsg::Note(text) => app.turns.tries.note = text,
        TriedMsg::Right => app.turns.tries.mark_right(),
        TriedMsg::Back => {
            let note = app.turns.tries.note.trim().trim_end_matches('.').to_owned();
            let Some((session, title)) = app.turns.tries.open.clone() else {
                return Task::none();
            };
            if note.is_empty() {
                return Task::none();
            }
            // What was written stays when the agent cannot take it.
            if let Some(task) = tell(app, session, &tried::sent_back(&title, &note)) {
                app.turns.tries.open = None;
                app.turns.tries.note.clear();
                return task;
            }
        }
        TriedMsg::Read(session, result, reply) => {
            let kept = result.and_then(|tried| keep(app, session, tried));
            crate::app::session_tools::answer(app, &reply, kept);
        }
    }
    Task::none()
}
