//! An approved mockup beside the built screen: attaching it, comparing, and what the person answers.

use super::{folder_of, TurnMsg};
use crate::app::{App, Msg};
use crate::mockup::{self, By, Compared, Mockup, Suggestion};
use crate::tried::{self, CompareView, Shot, Tried};
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use iced::advanced::image::Id;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

/// How far one press of an arrow key moves the slider.
const STEP: f32 = 0.05;
const OUTSIDE: &str = "Pick a picture from this project's folder or the temp folder.";

/// A picture read from disk, with the path that named it.
pub type Picked = (Shot, String);

#[derive(Debug, Clone)]
pub enum MockupMsg {
    /// Choose a mockup for a check in the file picker.
    Pick(SessionId, String),
    Picked(SessionId, String, Box<Result<Option<Picked>, String>>),
    /// The places of this mockup and built picture.
    Found(SessionId, String, (Id, Id), Box<Result<Compared, String>>),
    Open(SessionId, String),
    Close,
    Side(bool),
    Slide(f32),
    Step(f32),
    Tick(usize),
    Rename(usize),
    Name(String),
    Named,
    NameCancel,
    SendBack,
    Right,
    /// What `mockup_suggest` read.
    Suggested(
        SessionId,
        String,
        Box<Result<Picked, String>>,
        Sender<Reply>,
    ),
    Use(SessionId, String),
    Dismiss(SessionId, String),
}

fn msg(message: MockupMsg) -> Msg {
    Msg::Turn(TurnMsg::Mockup(message))
}

/// Reads the picture the person picked; the same folders as the agent's pictures.
fn read_picked(file: &Path, folder: &Path, temp: &Path) -> Result<Picked, String> {
    let path = file.to_string_lossy().into_owned();
    tried::allowed(&path, folder, temp).map_err(|_| OUTSIDE.to_string())?;
    Ok((tried::shot(&path, folder, temp)?, path))
}

fn pick(app: &App, session: SessionId, title: String) -> Task<Msg> {
    let Some(folder) = folder_of(app, session).map(PathBuf::from) else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose a mockup")
                .set_directory(&folder)
                .add_filter("Pictures", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            read_picked(file.path(), &folder, &std::env::temp_dir()).map(Some)
        },
        move |result| msg(MockupMsg::Picked(session, title.clone(), Box::new(result))),
    )
}

/// Looks for the places again, after the mockup or the built picture changed.
pub(super) fn compare_again(app: &App, session: SessionId, title: String) -> Task<Msg> {
    let Some(tried) = app.turns.tries.get(session, &title) else {
        return Task::none();
    };
    let Some(mockup) = &tried.mockup else {
        return Task::none();
    };
    let (approved, built) = (mockup.shot.full.clone(), tried.after.full.clone());
    let made_of = (approved.id(), built.id());
    crate::work::perform(
        async move { mockup::compare(&approved, &built) },
        move |result| {
            msg(MockupMsg::Found(
                session,
                title.clone(),
                made_of,
                Box::new(result),
            ))
        },
    )
}

fn found(
    app: &mut App,
    session: SessionId,
    title: &str,
    made_of: (Id, Id),
    result: Result<Compared, String>,
) {
    let Some(tried) = app.turns.tries.get_mut(session, title) else {
        return;
    };
    let built = tried.after.full.id();
    let Some(mockup) = tried.mockup.as_mut() else {
        return;
    };
    // Pictures may have been replaced while these were compared.
    if (mockup.shot.full.id(), built) == made_of {
        mockup.compared = Some(result);
    }
}

fn attach(app: &mut App, session: SessionId, title: String, picked: Picked) -> Task<Msg> {
    let at = chrono::Utc::now().timestamp_millis();
    let Some(tried) = app.turns.tries.get_mut(session, &title) else {
        return Task::none();
    };
    let (shot, path) = picked;
    tried.mockup = Some(Mockup::new(shot, path, at));
    tried.right = false;
    open(app, session, title.clone());
    compare_again(app, session, title)
}

fn open(app: &mut App, session: SessionId, title: String) {
    app.turns.tries.open = None;
    let side = app.turns.tries.compare.as_ref().is_some_and(|v| v.side);
    let mut view = CompareView::new(session, title);
    view.side = side;
    app.turns.tries.compare = Some(view);
}

/// The check the dialog shows.
fn shown(app: &mut App) -> Option<&mut Tried> {
    let view = app.turns.tries.compare.as_ref()?;
    let (session, title) = (view.session, view.title.clone());
    app.turns.tries.get_mut(session, &title)
}

fn places(app: &mut App) -> Option<&mut Compared> {
    shown(app)?.mockup.as_mut()?.found_mut()
}

fn view(app: &mut App) -> Option<&mut CompareView> {
    app.turns.tries.compare.as_mut()
}

/// Keeps the name being written, when it is one.
fn keep_name(app: &mut App) {
    let Some((at, words)) = view(app).and_then(|v| v.renaming.take()) else {
        return;
    };
    let Some(words) = mockup::name(&words) else {
        return;
    };
    let Some(compared) = places(app) else {
        return;
    };
    // Opening the field and leaving the words as they were changes nothing.
    if mockup::called(compared, at) != words {
        if let Some(place) = compared.places.get_mut(at) {
            place.name = Some((words, By::Person));
        }
    }
}

/// Sends the ticked places to the check's session. The dialog stays when the agent cannot take them.
fn send_back(app: &mut App) -> Task<Msg> {
    keep_name(app);
    let Some((view, tried)) = app.turns.tries.compared() else {
        return Task::none();
    };
    let session = view.session;
    let Some((mockup, compared)) = tried.mockup.as_ref().and_then(|m| Some((m, m.found()?))) else {
        return Task::none();
    };
    let words = mockup::sent_back(&tried.title, &mockup.path, &tried.picture, compared);
    let names: Vec<String> = (0..compared.places.len())
        .filter(|&at| compared.places[at].ticked)
        .map(|at| mockup::called(compared, at))
        .collect();
    let Some(task) = words.and_then(|words| super::tried::tell(app, session, &words)) else {
        return Task::none();
    };
    if let Some(mockup) = shown(app).and_then(|tried| tried.mockup.as_mut()) {
        mockup.sent = names;
    }
    app.turns.tries.compare = None;
    task
}

fn suggested(
    app: &mut App,
    session: SessionId,
    title: &str,
    result: Result<Picked, String>,
    reply: &Sender<Reply>,
) {
    let kept = result.and_then(|(shot, path)| {
        if !super::tried::on(app, session) {
            return Err(super::tried::OFF.into());
        }
        let tried = app.turns.tries.get_mut(session, title);
        let tried = tried.ok_or("That check is gone.")?;
        tried.suggested = Some(Suggestion { shot, path });
        Ok(serde_json::json!({ "suggested": true, "next": "The person decides whether to use it." }))
    });
    crate::app::session_tools::answer(app, reply, kept);
}

/// The message Escape sends while the dialog is open.
pub(in crate::app) fn escape(app: &App) -> Option<Msg> {
    let (view, _) = app.turns.tries.compared()?;
    Some(msg(match view.renaming {
        Some(_) => MockupMsg::NameCancel,
        None => MockupMsg::Close,
    }))
}

/// The arrow keys move the slider.
pub fn key(app: &App, event: &keyboard::Event) -> Option<Msg> {
    let (view, _) = app.turns.tries.compared()?;
    if view.side || view.renaming.is_some() {
        return None;
    }
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    match key {
        Key::Named(Named::ArrowLeft) => Some(msg(MockupMsg::Step(-STEP))),
        Key::Named(Named::ArrowRight) => Some(msg(MockupMsg::Step(STEP))),
        _ => None,
    }
}

pub(super) fn update(app: &mut App, message: MockupMsg) -> Task<Msg> {
    match message {
        MockupMsg::Pick(session, title) => return pick(app, session, title),
        MockupMsg::Picked(session, title, result) => match *result {
            Ok(Some(picked)) => return attach(app, session, title, picked),
            Ok(None) => {}
            Err(error) => app.status = error,
        },
        MockupMsg::Found(session, title, made_of, result) => {
            found(app, session, &title, made_of, *result);
        }
        MockupMsg::Open(session, title) => {
            open(app, session, title.clone());
            let tried = app.turns.tries.get(session, &title);
            let mockup = tried.and_then(|t| t.mockup.as_ref());
            if mockup.is_some_and(|m| m.compared.is_none()) {
                return compare_again(app, session, title);
            }
        }
        MockupMsg::Close => app.turns.tries.compare = None,
        MockupMsg::SendBack => return send_back(app),
        MockupMsg::Right => {
            if let Some(tried) = shown(app) {
                tried.right = true;
                app.turns.tries.compare = None;
            }
        }
        MockupMsg::Suggested(session, title, result, reply) => {
            suggested(app, session, &title, *result, &reply);
        }
        MockupMsg::Use(session, title) => {
            let tried = app.turns.tries.get_mut(session, &title);
            if let Some(offer) = tried.and_then(|t| t.suggested.take()) {
                return attach(app, session, title, (offer.shot, offer.path));
            }
        }
        MockupMsg::Dismiss(session, title) => {
            if let Some(tried) = app.turns.tries.get_mut(session, &title) {
                tried.suggested = None;
            }
        }
        other => change(app, other),
    }
    Task::none()
}

/// What only changes how the dialog looks, and the places in it.
fn change(app: &mut App, message: MockupMsg) {
    match message {
        MockupMsg::Side(side) => {
            if let Some(view) = view(app) {
                view.side = side;
            }
        }
        MockupMsg::Slide(at) => {
            if let Some(view) = view(app) {
                view.at = at.clamp(0.0, 1.0);
            }
        }
        MockupMsg::Step(by) => {
            if let Some(view) = view(app) {
                view.at = (view.at + by).clamp(0.0, 1.0);
            }
        }
        MockupMsg::Tick(at) => {
            if let Some(place) = places(app).and_then(|c| c.places.get_mut(at)) {
                place.ticked = !place.ticked;
            }
        }
        MockupMsg::Rename(at) => {
            keep_name(app);
            let words = places(app).map(|compared| mockup::called(compared, at));
            if let (Some(view), Some(words)) = (view(app), words) {
                view.renaming = Some((at, words));
            }
        }
        MockupMsg::Name(words) => {
            if let Some((_, held)) = view(app).and_then(|v| v.renaming.as_mut()) {
                *held = words.chars().take(mockup::NAME_MAX).collect();
            }
        }
        MockupMsg::Named => keep_name(app),
        MockupMsg::NameCancel => {
            if let Some(view) = view(app) {
                view.renaming = None;
            }
        }
        _ => {}
    }
}
