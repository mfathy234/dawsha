//! Drawing on a picture of a check and sending a marked copy back to its session.

use super::{held_back, TurnMsg};
use crate::app::{App, Msg};
use crate::drawing::editor::{EditorMsg, Tool};
use crate::drawing::model::Pt;
use crate::drawing::svg::Colors;
use crate::markup::{self, Which};
use crate::tried::Tried;
use dawsha_core::ids::SessionId;
use iced::keyboard::{self, key::Named, Key};
use iced::widget::image::Handle;
use iced::widget::{operation, Id};
use iced::Task;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum MarkupMsg {
    Open(SessionId, String, Which),
    Show(Which),
    Edit(EditorMsg),
    CommentTool,
    Pin(Pt),
    PinText(String),
    PinDone,
    PinEdit(usize),
    PinRemove(usize),
    Close,
    Keep,
    Discard,
    Stay,
    Send,
    Written(SessionId, String, Which, Box<Result<PathBuf, String>>),
    Cleared,
}

fn msg(message: MarkupMsg) -> Msg {
    Msg::Turn(TurnMsg::Markup(message))
}

/// The picture as it is now and how tall it is for its width.
fn picture_of(tried: &Tried, which: Which) -> Option<(Handle, f32)> {
    match which {
        Which::Built => Some((tried.after.full.clone(), tried.after.ratio)),
        Which::Mockup => {
            let mockup = tried.mockup.as_ref()?;
            Some((mockup.shot.full.clone(), mockup.shot.ratio))
        }
    }
}

fn show(app: &mut App, session: SessionId, title: &str, which: Which) {
    let tried = app.turns.tries.get(session, title);
    if let Some((picture, ratio)) = tried.and_then(|tried| picture_of(tried, which)) {
        let marking = &mut app.turns.tries.marking;
        marking.show(session, title, which, picture, ratio);
    }
}

/// Removes marked copies that nothing points at any more.
pub(super) fn delete(files: Vec<PathBuf>) -> Task<Msg> {
    if files.is_empty() {
        return Task::none();
    }
    crate::work::perform(
        async move {
            for file in files {
                let _ = std::fs::remove_file(file);
            }
        },
        |()| msg(MarkupMsg::Cleared),
    )
}

/// Writes the marked copy off the window's thread; sending waits for it.
fn send(app: &mut App) -> Task<Msg> {
    let Some((view, _)) = app.turns.tries.marking.open() else {
        return Task::none();
    };
    let (session, title, which) = (view.session, view.title.clone(), view.which);
    if let Some(why) = held_back(app, session) {
        refused(app, why);
        return Task::none();
    }
    let colors = Colors::of(&crate::theme::palette_of(&app.settings));
    let Some(drawing) = app.turns.tries.marking.open_mut() else {
        return Task::none();
    };
    drawing.editor.finish_words();
    drawing.keep_text();
    if drawing.busy || !drawing.marked() {
        return Task::none();
    }
    drawing.busy = true;
    drawing.editor.said = None;
    let picture = drawing.picture.clone();
    let overlay = drawing.overlay(&colors);
    let folder = dawsha_supervisor::paths::data_dir().join("marked");
    crate::work::perform(
        async move { markup::write(&picture, &overlay, &folder) },
        move |path| {
            msg(MarkupMsg::Written(
                session,
                title.clone(),
                which,
                Box::new(path),
            ))
        },
    )
}

/// Says under the picture why the marks did not go; they stay.
fn refused(app: &mut App, why: String) {
    if let Some(drawing) = app.turns.tries.marking.open_mut() {
        drawing.editor.said = Some(why.clone());
    }
    app.status = why;
}

/// Sends the written copy. When the agent cannot take it, the marks stay as they were.
fn written(
    app: &mut App,
    session: SessionId,
    title: &str,
    which: Which,
    path: Result<PathBuf, String>,
) -> Task<Msg> {
    let drawing = app.turns.tries.marking.get(session, title, which);
    let comments = drawing.map(|drawing| drawing.comments());
    let (path, comments) = match (path, comments) {
        (Ok(path), Some(comments)) => (path, comments),
        // The marks were discarded or their picture removed meanwhile.
        (Ok(path), None) => return delete(vec![path]),
        (Err(error), _) => {
            app.status = error;
            let marking = &mut app.turns.tries.marking;
            marking.sent(session, title, which, &PathBuf::new(), false);
            return Task::none();
        }
    };
    let words = markup::sent_back(title, which, &path, &comments);
    let task = super::tried::tell(app, session, &words);
    let marking = &mut app.turns.tries.marking;
    marking.sent(session, title, which, &path, task.is_some());
    let Some(task) = task else {
        let why = app.status.clone();
        refused(app, why);
        return delete(vec![path]);
    };
    if let Some(tried) = app.turns.tries.get_mut(session, title) {
        tried.asked = comments;
        tried.told = true;
    }
    app.turns.tries.open = None;
    app.turns.tries.compare = None;
    task
}

/// The message Escape sends while the drawing dialog is open.
pub(in crate::app) fn escape(app: &App) -> Option<Msg> {
    let (view, drawing) = app.turns.tries.marking.open()?;
    let editor = &drawing.editor;
    Some(msg(if view.asking {
        MarkupMsg::Stay
    } else if editor.typing.is_some() {
        MarkupMsg::Edit(EditorMsg::WordsDone)
    } else if drawing.field.is_some() {
        MarkupMsg::PinDone
    } else {
        MarkupMsg::Close
    }))
}

/// The keys of the drawing dialog: Ctrl+Z and Ctrl+Y. The arrows do nothing to what is behind it.
pub(in crate::app) fn key(app: &App, event: &keyboard::Event) -> Option<Msg> {
    app.turns.tries.marking.open()?;
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    match key {
        Key::Named(Named::ArrowLeft | Named::ArrowRight) => Some(msg(MarkupMsg::Cleared)),
        Key::Character(c) if modifiers.control() => match c.to_lowercase().as_str() {
            "z" if cfg!(target_os = "macos") && modifiers.shift() => {
                Some(msg(MarkupMsg::Edit(EditorMsg::Redo)))
            }
            "z" => Some(msg(MarkupMsg::Edit(EditorMsg::Undo))),
            "y" => Some(msg(MarkupMsg::Edit(EditorMsg::Redo))),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn update(app: &mut App, message: MarkupMsg) -> Task<Msg> {
    let marking = &mut app.turns.tries.marking;
    match message {
        MarkupMsg::Open(session, title, which) => show(app, session, &title, which),
        MarkupMsg::Show(which) => {
            if let Some(view) = marking.view.clone() {
                marking.keep_marks();
                show(app, view.session, &view.title, which);
            }
        }
        MarkupMsg::Close => marking.close(),
        MarkupMsg::Keep => marking.keep_marks(),
        MarkupMsg::Discard => marking.discard(),
        MarkupMsg::Stay => {
            if let Some(view) = marking.view.as_mut() {
                view.asking = false;
            }
        }
        MarkupMsg::Send => return send(app),
        MarkupMsg::Written(session, title, which, path) => {
            return written(app, session, &title, which, *path);
        }
        MarkupMsg::Cleared => {}
        other => return change(app, other),
    }
    Task::none()
}

/// What changes the marks. Nothing changes while they are being sent.
fn change(app: &mut App, message: MarkupMsg) -> Task<Msg> {
    let Some(drawing) = app.turns.tries.marking.open_mut() else {
        return Task::none();
    };
    if drawing.busy {
        return Task::none();
    }
    let field = match message {
        MarkupMsg::Edit(EditorMsg::WordsAt { .. }) => Some(crate::drawing::WORDS_ID),
        MarkupMsg::Pin(_) | MarkupMsg::PinEdit(_) => Some(markup::FIELD_ID),
        _ => None,
    };
    match message {
        MarkupMsg::Edit(EditorMsg::Tool(tool)) => drawing.set_tool(tool),
        MarkupMsg::Edit(message) => drawing.editor.update(message),
        MarkupMsg::CommentTool => {
            drawing.editor.update(EditorMsg::Tool(Tool::Pen));
            drawing.commenting = true;
        }
        MarkupMsg::Pin(at) => drawing.pin(at),
        MarkupMsg::PinText(words) => {
            if let Some((_, held)) = drawing.field.as_mut() {
                *held = words.chars().take(markup::TEXT_MAX).collect();
            }
        }
        MarkupMsg::PinDone => drawing.keep_text(),
        MarkupMsg::PinEdit(at) => {
            drawing.keep_text();
            let words = drawing.pins.get(at).map(|pin| pin.text.clone());
            drawing.field = words.map(|words| (at, words));
        }
        MarkupMsg::PinRemove(at) => drawing.remove_pin(at),
        _ => {}
    }
    field.map_or_else(Task::none, |id| operation::focus(Id::new(id)))
}
