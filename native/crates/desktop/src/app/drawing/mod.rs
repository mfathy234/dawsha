//! The window's side of hand drawing: opening a note's drawing, saving it on Done, and the keys.

mod save;
mod share;
mod show;

use super::notebook::diagrams::{Art, Goal};
use super::{notebook, notebook_links as links, App, Msg};
use crate::diagram_draw as draw;
use crate::drawing::block::Block;
use crate::drawing::editor::{Ask, Editor, EditorMsg};
use crate::drawing::history::Items;
use crate::drawing::lifecycle::{self, Gone};
use crate::drawing::model::Item;
use crate::drawing::store::{self, Saved};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::{operation, Id};
use iced::Task;
use std::path::PathBuf;
use std::sync::Arc;

pub use share::target;
pub(super) use show::settle;
pub use show::{key as picture_key, Place};

#[derive(Debug, Default)]
pub struct Drawings {
    pub open: Option<Box<Open>>,
    /// Counts the editors opened, so late answers for a closed one are dropped.
    number: u64,
    /// The pictures of the drawings on screen.
    pub art: Art,
    /// The drawing whose removal is being asked about.
    pub removing: Option<Place>,
    /// What the last copy or save of a note's drawing said.
    pub said: Option<(Place, String)>,
    /// What typing took out of a note, until its file may go.
    pub(super) dropped: Vec<Gone>,
}

#[derive(Debug)]
pub struct Open {
    pub editor: Editor,
    /// The file it was read from; none for a new drawing.
    pub id: Option<String>,
    /// The note that file was made in.
    owner: String,
    /// The note it belongs to; none until a new note is made on Done.
    pub note: Option<String>,
    /// The project of that new note.
    project: Option<String>,
    pub save_menu: bool,
    pub busy: bool,
    number: u64,
}

#[derive(Debug, Clone)]
pub enum DrawingMsg {
    /// A new drawing, for a note or for a new note of a project.
    New {
        note: Option<String>,
        project: Option<String>,
    },
    /// Carry on with the drawing `id` of a note.
    Open {
        note: String,
        id: String,
    },
    Loaded {
        number: u64,
        note: String,
        id: String,
        saved: Result<Saved, store::Fault>,
    },
    Edit(EditorMsg),
    Cancel,
    Discard,
    Done,
    Written {
        number: u64,
        note: String,
        created: i64,
        old: String,
        block: Block,
        result: Result<(), store::Fault>,
    },
    SaveMenu(bool),
    SaveAs {
        png: bool,
    },
    Copy,
    Send,
    Sent(dawsha_core::ids::SessionId, Result<PathBuf, String>),
    /// What Copy or Save ended with.
    Told(Option<String>),
    Released(Result<(), String>),
    Kept(draw::Colors, String, Result<draw::Picture, draw::Fault>),
    CardCopy(Place),
    CardSave(Place),
    CardSaid(Place, Option<String>),
    AskRemove(Place),
    KeepDrawing,
    Remove(Place),
}

/// "Drawing" in the chooser: a new one, for the note or the new note the chooser was opened for.
pub(super) fn start(app: &mut App, goal: Goal) -> Task<Msg> {
    let (note, project) = match goal {
        Goal::Into(id) => (Some(id), None),
        Goal::Fresh => (None, notebook::draft_project(app)),
    };
    update(app, DrawingMsg::New { note, project })
}

fn open_editor(app: &mut App, open: Open) {
    app.drawing.open = Some(Box::new(open));
}

fn blank(app: &mut App, note: Option<String>, project: Option<String>) -> Open {
    app.drawing.number += 1;
    Open {
        editor: Editor::new("", Items::new()),
        id: None,
        owner: String::new(),
        note,
        project,
        save_menu: false,
        busy: false,
        number: app.drawing.number,
    }
}

fn load(app: &mut App, note: String, id: String) -> Task<Msg> {
    app.drawing.number += 1;
    let number = app.drawing.number;
    let key = id.clone();
    crate::work::perform(
        async move { store::load(&store::folder(), &key) },
        move |saved| {
            Msg::Drawing(DrawingMsg::Loaded {
                number,
                note,
                id,
                saved,
            })
        },
    )
}

fn loaded(
    app: &mut App,
    number: u64,
    note: String,
    id: String,
    saved: Result<Saved, store::Fault>,
) {
    if number != app.drawing.number || app.drawing.open.is_some() {
        return;
    }
    let saved = match saved {
        Ok(saved) => saved,
        Err(fault) => {
            app.status = fault.to_string();
            return;
        }
    };
    let Some(item) = notebook::find(app, &note) else {
        return;
    };
    if !lifecycle::may_open(item, &saved.note) {
        app.status = "This drawing was not made in this note.".to_string();
        return;
    }
    let items: Items = saved
        .items
        .into_iter()
        .map(|mark| Arc::new(Item::new(mark)))
        .collect();
    let open = Open {
        editor: Editor::new(&saved.name, items),
        id: Some(id),
        owner: saved.note,
        note: Some(note),
        project: None,
        save_menu: false,
        busy: false,
        number,
    };
    open_editor(app, open);
}

fn cancel(app: &mut App) {
    let Some(open) = app.drawing.open.as_mut().filter(|open| !open.busy) else {
        return;
    };
    match open.editor.changed() {
        true => open.editor.ask = Some(Ask::Discard),
        false => app.drawing.open = None,
    }
}

/// Removes the files of deleted notes, only after the list without them is on disk.
pub(super) fn release(app: &App, gone: Vec<Gone>) -> Task<Msg> {
    let Some(path) = app.settings_file.clone().filter(|_| !gone.is_empty()) else {
        return Task::none();
    };
    let write = super::prefs::prepare_write(path, &app.settings);
    let left = app.settings.home_todos.clone();
    crate::work::perform(
        async move {
            write()?;
            lifecycle::release(&store::folder(), &gone, &left)
        },
        |result| Msg::Drawing(DrawingMsg::Released(result)),
    )
}

fn edit(app: &mut App, message: EditorMsg) -> Task<Msg> {
    let Some(open) = app.drawing.open.as_mut().filter(|open| !open.busy) else {
        return Task::none();
    };
    let words = matches!(message, EditorMsg::WordsAt { .. });
    open.save_menu = false;
    open.editor.update(message);
    match words {
        true => operation::focus(Id::new(crate::drawing::WORDS_ID)),
        false => Task::none(),
    }
}

/// Words still being typed belong to the picture that leaves.
fn settle_words(app: &mut App) {
    if let Some(open) = app.drawing.open.as_mut() {
        open.editor.finish_words();
    }
}

pub(super) fn update(app: &mut App, message: DrawingMsg) -> Task<Msg> {
    if matches!(
        message,
        DrawingMsg::Copy | DrawingMsg::Send | DrawingMsg::SaveAs { .. }
    ) {
        settle_words(app);
    }
    match message {
        DrawingMsg::New { note, project } => {
            let open = blank(app, note, project);
            open_editor(app, open);
        }
        DrawingMsg::Open { note, id } => return load(app, note, id),
        DrawingMsg::Loaded {
            number,
            note,
            id,
            saved,
        } => loaded(app, number, note, id, saved),
        DrawingMsg::Edit(message) => return edit(app, message),
        DrawingMsg::Cancel => cancel(app),
        DrawingMsg::Discard => app.drawing.open = None,
        DrawingMsg::Done => return save::done(app),
        DrawingMsg::Written {
            number,
            note,
            created,
            old,
            block,
            result,
        } => return save::written(app, number, (note, created, old), block, result),
        DrawingMsg::SaveMenu(shown) => {
            if let Some(open) = app.drawing.open.as_mut() {
                open.save_menu = shown;
            }
        }
        DrawingMsg::SaveAs { png } => return share::save_as(app, png),
        DrawingMsg::Copy => return share::copy(app),
        DrawingMsg::Send => return share::send(app),
        DrawingMsg::Sent(session, path) => return share::sent(app, session, path),
        DrawingMsg::Told(Some(words)) => share::say(app, words),
        DrawingMsg::Released(Err(why)) => share::say(app, why),
        DrawingMsg::Told(None) | DrawingMsg::Released(Ok(())) => {}
        DrawingMsg::Kept(colors, key, drawn) => app.drawing.art.put(colors, key, drawn),
        DrawingMsg::CardCopy(place) => return show::card_copy(app, place),
        DrawingMsg::CardSave(place) => return show::card_save(app, place),
        DrawingMsg::CardSaid(place, words) => {
            app.drawing.said = words.map(|words| (place, words));
        }
        DrawingMsg::AskRemove(place) => app.drawing.removing = Some(place),
        DrawingMsg::KeepDrawing => app.drawing.removing = None,
        DrawingMsg::Remove(place) => return show::remove(app, place),
    }
    Task::none()
}

/// Where Escape goes: what lies on top is put away first, then the drawing is left.
fn escape(app: &mut App) {
    let Some(open) = app.drawing.open.as_mut() else {
        return;
    };
    if std::mem::take(&mut open.save_menu) || open.editor.escape() {
        return;
    }
    cancel(app);
}

/// Every key while the drawing is open stays with it.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Task<Msg> {
    if let Some(to) = super::focus_keys::step(event) {
        return crate::ui::focus_nav::go(to);
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return Task::none();
    };
    if *key == Key::Named(Named::Escape) {
        escape(app);
        return Task::none();
    }
    let letter = match key {
        Key::Character(c) => c.to_ascii_lowercase(),
        _ => String::new(),
    };
    let message = match letter.as_str() {
        "z" if modifiers.command() && modifiers.shift() => EditorMsg::Redo,
        "z" if modifiers.command() => EditorMsg::Undo,
        "y" if modifiers.command() => EditorMsg::Redo,
        _ if matches!(key, Key::Named(Named::Delete | Named::Backspace)) => {
            EditorMsg::DeleteSelected
        }
        _ => return Task::none(),
    };
    edit(app, message)
}
