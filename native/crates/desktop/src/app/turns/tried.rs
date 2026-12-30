//! "Tried in the app": the switch per project, what the agent shows and what the person answers.

use super::checks::project_of;
use super::{folder_of, held_back, say, sidebar, TurnMsg};
use crate::app::prefs::change_settings;
use crate::app::{position, App, Msg};
use crate::tried::{self, Copied, Full, Tried};
use crate::ui::zoomed::Lens;
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;
use std::path::Path;
use std::sync::mpsc::Sender;

const ASK: &str = "Open the app and try what you changed in this session. Take a picture of each result and add it with checks_show. Stop only programs you started yourself, by their process id, never by name or port.";
pub(in crate::app) const OFF: &str = "Pictures are off for this project. The person can turn them on in the Checks tab of In this chat.";
/// What a session is told when it starts in a project with pictures on.
const TOLD: &str = "The person turned on pictures of the work for this project. After you change something a person can see, open the app with the browser tools you have, try each thing you changed, take a picture of the result and add it with checks_show. When you can, take a picture before the change too. Say so when something did not work. A picture of a design and not of the running app goes in with mockup set to true. If you cannot open the app, tell the person instead of guessing. Stop only programs you started yourself, by their process id, never by name or port.";

/// How long the button of a copied picture says so.
const COPIED: std::time::Duration = std::time::Duration::from_secs(2);

/// How much closer one press of a zoom button or key goes.
pub const CLOSER: f32 = 1.4;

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
    /// The one before or after the open one.
    Step(isize),
    /// The open one fills the window, from before the change or after it; None leaves that.
    Full(Option<bool>),
    Lens(Lens),
    Note(String),
    /// Copy one picture; answered with why it failed.
    Copy(Copied),
    CopyDone(Copied, Result<(), String>),
    /// The button of a copied picture says "Copy" again.
    CopyRest(Copied),
    Right,
    /// Ask before removing one picture, or all of the session's.
    RemoveAsk(SessionId, Option<String>),
    RemoveCancel,
    RemoveRun,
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

pub(in crate::app) fn on(app: &App, session: SessionId) -> bool {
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
    for file in app.turns.tries.keep(&live) {
        std::thread::spawn(move || std::fs::remove_file(file));
    }
    app.turns.tries.add(session, tried);
    Ok(serde_json::json!({ "shown": true }))
}

/// Types `words` at the agent; false when it cannot take them now.
pub(super) fn tell(app: &mut App, session: SessionId, words: &str) -> Option<Task<Msg>> {
    if let Some(why) = held_back(app, session) {
        app.status = why;
        return None;
    }
    say(app, session, words)
}

fn opened(app: &mut App) -> Option<&mut Tried> {
    let (session, title) = app.turns.tries.open.clone()?;
    app.turns.tries.get_mut(session, &title)
}

/// Left and Right move through the open pictures and Ctrl+C copies the open one. A field being typed in keeps its arrows: they never get here.
pub fn key(app: &App, event: &keyboard::Event) -> Option<Msg> {
    app.turns.tries.opened()?;
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if modifiers.command() && key.to_latin(*physical_key) == Some('c') {
        let (session, title) = app.turns.tries.open.clone()?;
        let which = Copied {
            session,
            title,
            before: app.turns.tries.full.is_some_and(|full| full.before),
        };
        return Some(Msg::Turn(TurnMsg::Tried(TriedMsg::Copy(which))));
    }
    if modifiers.is_empty() || *modifiers == keyboard::Modifiers::SHIFT {
        if let Some(message) = full_key(app.turns.tries.full, key.as_ref()) {
            return Some(sent(message));
        }
    }
    let by = match key {
        Key::Named(Named::ArrowLeft) => -1,
        Key::Named(Named::ArrowRight) => 1,
        _ => return None,
    };
    Some(Msg::Turn(TurnMsg::Tried(TriedMsg::Step(by))))
}

/// F fills the window with the open picture, and + - 0 zoom it there.
fn full_key(full: Option<Full>, key: Key<&str>) -> Option<TriedMsg> {
    let Key::Character(key) = key else {
        return None;
    };
    let lens = full.map(|full| full.lens);
    match key {
        "f" | "F" => Some(TriedMsg::Full(full.is_none().then_some(false))),
        "+" | "=" => Some(TriedMsg::Lens(lens?.closer(CLOSER))),
        "-" | "_" => Some(TriedMsg::Lens(lens?.closer(1.0 / CLOSER))),
        "0" => lens.map(|_| TriedMsg::Lens(Lens::default())),
        _ => None,
    }
}

fn sent(message: TriedMsg) -> Msg {
    Msg::Turn(TurnMsg::Tried(message))
}

/// Copies the picture as it is kept here, so it works after the agent's file has gone.
fn copy(app: &App, which: Copied) -> Task<Msg> {
    let shot = app
        .turns
        .tries
        .get(which.session, &which.title)
        .and_then(|tried| {
            if which.before {
                tried.before.as_ref()
            } else {
                Some(&tried.after)
            }
        });
    let Some(bytes) = shot.and_then(tried::Shot::encoded) else {
        return Task::none();
    };
    crate::work::perform(
        async move { crate::chat_image_action::copy_to_clipboard(&bytes) },
        move |result| sent(TriedMsg::CopyDone(which, result)),
    )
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
        TriedMsg::Open(which) => (app.turns.tries.open, app.turns.tries.full) = (which, None),
        TriedMsg::Full(side) => {
            let tries = &mut app.turns.tries;
            // Before and after are compared at the same place.
            let lens = tries.full.map_or_else(Lens::default, |full| full.lens);
            tries.full = side.map(|before| Full { before, lens });
        }
        TriedMsg::Lens(lens) => {
            if let Some(full) = &mut app.turns.tries.full {
                full.lens = lens;
            }
        }
        TriedMsg::Step(by) => app.turns.tries.step(by),
        TriedMsg::Note(text) => {
            if let Some(tried) = opened(app) {
                tried.draft = text;
            }
        }
        TriedMsg::Copy(which) => return copy(app, which),
        TriedMsg::CopyDone(which, Ok(())) => {
            app.turns.tries.copied = Some(which.clone());
            return Task::perform(tokio::time::sleep(COPIED), move |()| {
                sent(TriedMsg::CopyRest(which))
            });
        }
        TriedMsg::CopyDone(_, Err(why)) => app.status = why,
        TriedMsg::CopyRest(which) => {
            if app.turns.tries.copied.as_ref() == Some(&which) {
                app.turns.tries.copied = None;
            }
        }
        TriedMsg::Right => app.turns.tries.mark_right(),
        TriedMsg::RemoveAsk(session, title) => app.turns.tries.removing = Some((session, title)),
        TriedMsg::RemoveCancel => app.turns.tries.removing = None,
        TriedMsg::RemoveRun => {
            if let Some((session, title)) = app.turns.tries.removing.take() {
                let files = app.turns.tries.remove(session, title.as_deref());
                return super::markup::delete(files);
            }
        }
        TriedMsg::Back => {
            let Some((session, tried)) = app.turns.tries.opened() else {
                return Task::none();
            };
            let (title, note) = (tried.title.clone(), tried.draft.trim());
            let note = note.trim_end_matches('.').to_owned();
            if note.is_empty() {
                return Task::none();
            }
            // What was written stays when the agent cannot take it.
            if let Some(task) = tell(app, session, &tried::sent_back(&title, &note)) {
                if let Some(tried) = opened(app) {
                    tried.draft.clear();
                }
                app.turns.tries.open = None;
                return task;
            }
        }
        TriedMsg::Read(session, result, reply) => {
            let title = result
                .as_ref()
                .as_ref()
                .ok()
                .map(|tried| tried.title.clone());
            let kept = result.and_then(|tried| keep(app, session, tried));
            let again = kept.is_ok();
            crate::app::session_tools::answer(app, &reply, kept);
            if let Some(title) = title.filter(|_| again) {
                return super::mockup::compare_again(app, session, title);
            }
        }
    }
    Task::none()
}
