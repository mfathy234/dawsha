//! A drawing where its note shows it: the picture, the card's actions and letting go of a file its note no longer
//! names.

use super::{release, App, DrawingMsg, Msg};
use crate::app::notebook::diagrams::{copy_picture, said, stem};
use crate::app::notebook::{self as page, find};
use crate::app::Layout;
use crate::diagram_draw::{self as draw, Format};
use crate::drawing::svg::Colors as Inks;
use crate::drawing::{lifecycle, store};
use crate::home_todos::HomeTodo;
use crate::note_blocks as blocks;
use crate::notebook as data;
use crate::sessions_prefs::SideTab;
use iced::Task;

/// A drawing of a note: the note's id and the drawing's.
pub type Place = (String, String);

/// What a picture is kept by. An agent's note only ever shows a file that was made in it.
pub fn key(item: &HomeTodo, id: &str) -> String {
    let only = match item.author {
        Some(_) => item.id.as_str(),
        None => "",
    };
    format!("{id}|{only}")
}

fn paint(key: &str, inks: &Inks) -> Result<draw::Picture, draw::Fault> {
    let (id, only) = key.split_once('|').unwrap_or((key, ""));
    let only = Some(only).filter(|only| !only.is_empty());
    lifecycle::document(&store::folder(), id, only, inks)
        .map(|document| draw::picture(&document))
        .map_err(|fault| draw::Fault {
            line: None,
            reason: fault.to_string(),
        })
}

/// The pictures the screen shows now.
fn wanted(app: &App) -> Vec<String> {
    let page = app.layout == Layout::Notes && app.notebook.shown == page::Shown::Notes;
    let panel = app.side_tab_on_screen() == Some(SideTab::Notes);
    let mut keys = Vec::new();
    let editing = app.notebook.editing.as_ref().filter(|_| page || panel);
    if let Some((editing, item)) = editing.and_then(|e| Some((e, find(app, &e.id)?))) {
        keys.extend(editing.drawings().iter().map(|id| key(item, id)));
    }
    if panel {
        let here = |item: &&HomeTodo| {
            item.note && crate::app::notebook_links::links_pane(app, item, app.focused)
        };
        for item in app.settings.home_todos.iter().filter(here) {
            let drawings = blocks::drawings(&item.body);
            keys.extend(drawings.iter().map(|drawn| key(item, &drawn.id)));
        }
    }
    keys
}

/// Reads the files whose pictures are on screen, away from the window's thread.
pub(in crate::app) fn settle(app: &mut App) -> Task<Msg> {
    let colors = draw::Colors::now(&app.settings);
    let wanted = wanted(app);
    let mut tasks = vec![release_dropped(app)];
    for wanted in &wanted {
        if !app.drawing.art.want(colors, wanted) {
            continue;
        }
        let inks = Inks::of(&crate::theme::palette_of(&app.settings));
        let (read, kept) = (wanted.clone(), wanted.clone());
        tasks.push(crate::work::perform(
            async move { paint(&read, &inks) },
            move |drawn| Msg::Drawing(DrawingMsg::Kept(colors, kept, drawn)),
        ));
    }
    app.drawing.art.prune(colors, &wanted);
    Task::batch(tasks)
}

/// Releases what typing took out of a note, once that is saved and the note is no longer in the editor.
fn release_dropped(app: &mut App) -> Task<Msg> {
    if app.drawing.dropped.is_empty() || app.notebook.unsaved.is_some() {
        return Task::none();
    }
    let editing = app.notebook.editing.as_ref().map(|e| e.id.as_str());
    let (held, ready) = std::mem::take(&mut app.drawing.dropped)
        .into_iter()
        .partition(|gone| Some(gone.note.as_str()) == editing);
    app.drawing.dropped = held;
    release(app, ready)
}

fn picture_of(app: &App, place: &Place) -> Option<(draw::Picture, String)> {
    let item = find(app, &place.0)?;
    let colors = draw::Colors::now(&app.settings);
    let drawn = app.drawing.art.get(colors, &key(item, &place.1))?;
    let name = blocks::drawings(&item.body)
        .into_iter()
        .find(|drawn| drawn.id == place.1)?
        .name;
    Some((drawn.as_ref().ok()?.clone(), name))
}

pub(super) fn file_stem(name: &str) -> String {
    match name.trim() {
        "" => "drawing".to_string(),
        name => stem(name),
    }
}

fn card_said(place: Place, result: Result<Option<String>, String>, copied: bool) -> Msg {
    Msg::Drawing(DrawingMsg::CardSaid(place, said(result, copied)))
}

pub(super) fn card_copy(app: &App, place: Place) -> Task<Msg> {
    let Some((picture, _)) = picture_of(app, &place) else {
        return Task::none();
    };
    let ground = draw::Colors::now(&app.settings).stage;
    crate::work::perform(copy_picture(picture.svg, ground), move |result| {
        card_said(place, result, true)
    })
}

pub(super) fn card_save(app: &App, place: Place) -> Task<Msg> {
    let Some((picture, name)) = picture_of(app, &place) else {
        return Task::none();
    };
    let ground = draw::Colors::now(&app.settings).stage;
    let svg = draw::with_ground(&picture.svg, ground);
    let work = draw::save(svg.into(), file_stem(&name), Format::Either, ground);
    crate::work::perform(work, move |result| card_said(place, result, false))
}

/// Takes the block out of its note, then lets its file go.
pub(super) fn remove(app: &mut App, (note, id): Place) -> Task<Msg> {
    app.drawing.removing = None;
    let Some(item) = find(app, &note) else {
        return Task::none();
    };
    let body = data::clean_body(&blocks::remove_drawing(&item.body, &id));
    let gone = lifecycle::dropped(&item.body, &body, &note, item.author.is_some());
    let next = data::changed(
        &app.settings.home_todos,
        &note,
        crate::services::now_millis(),
        |item| HomeTodo {
            body: body.clone(),
            ..item.clone()
        },
    );
    let saved = page::commit(app, next);
    page::reread(app, &note);
    Task::batch([saved, release(app, gone)])
}
