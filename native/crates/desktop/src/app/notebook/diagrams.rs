//! Diagrams inside notes: the chooser, the editor dialog, what each diagram of a note offers, and removing one.

mod art;
mod chat;
mod draft;
mod out;

pub use art::Art;
pub use chat::{add as add_from_chat, open as open_from_chat};
pub use draft::{Draft, EditorMenu, Goal, Pick};
pub(in crate::app) use out::{copy_picture, said, stem};
use out::{out, send_to};

use super::{add, change, draft_project, find, now, open, reread, reveal, Shown, NEW_NOTE};
use crate::app::{notebook_links as links, App, Layout, Msg};
use crate::diagram_draw::{self as draw, Colors, Fault, Format, Picture};
use crate::diagram_edit::{RowChange, Start};
use crate::diagram_rows::Rows;
use crate::home_todos::HomeTodo;
use crate::sessions_prefs::SideTab;
use crate::{note_blocks as blocks, notebook};
use iced::widget::operation::{self, AbsoluteOffset};
use iced::widget::text_editor::Action;
use iced::widget::Id;
use iced::Task;

/// The scroll area of a note's sheet, and of the editor's text.
pub const SHEET: &str = "note-sheet";
pub const CODE: &str = "diagram-code";
/// The scroll area of the simple editor, and what its text fields are named after.
pub const ROWS: &str = "diagram-rows";
pub const PERSON: &str = "person";
pub const STEP: &str = "step";
pub const NODE: &str = "node";
const LINE: f32 = 20.0;
const NO_ROOM: &str = "A note holds 20,000 characters; this diagram does not fit.";
const GONE: &str = "That diagram is not in the note any more.";
const UNTITLED: &str = "Untitled diagram";

/// Which diagram of which note.
pub type Place = (String, usize);

#[derive(Debug, Default)]
pub struct Diagrams {
    pub art: Art,
    pub chooser: Option<Goal>,
    pub editor: Option<Box<Draft>>,
    /// The diagram a removal is asked about.
    pub removing: Option<Place>,
    /// What the last copy or save of a note's diagram said.
    pub said: Option<(Place, String)>,
}

#[derive(Debug, Clone)]
pub enum DiagramMsg {
    Choose(Goal),
    CloseChooser,
    Start(Start),
    Edit(String, usize),
    Text(Action),
    Simple(bool),
    Row(RowChange),
    /// Ask before a box that arrows point at is removed; None keeps it.
    AskBox(Option<usize>),
    Menu(Option<EditorMenu>),
    Zoom(Option<f32>),
    Drawn(u64, Result<Picture, Fault>),
    Kept(Colors, String, Result<Picture, Fault>),
    Cancel,
    KeepEditing,
    Discard,
    Done,
    Copy,
    Save(Format),
    SendTo(usize),
    Said(Option<String>),
    CardCopy(Place),
    CardSave(Place),
    CardSaid(Place, Option<String>),
    AskRemove(Place),
    KeepDiagram,
    Remove(Place),
}

fn wrap(message: DiagramMsg) -> Msg {
    Msg::Notebook(super::NotebookMsg::Diagram(message))
}

/// What Escape and a press beside the dialog do.
pub(in crate::app) fn dismiss(app: &App) -> Option<Msg> {
    let held = &app.notebook.diagrams;
    let message = match &held.editor {
        Some(editor) if editor.leaving => DiagramMsg::KeepEditing,
        Some(editor) if editor.removing.is_some() => DiagramMsg::AskBox(None),
        Some(editor) if editor.menu.is_some() => DiagramMsg::Menu(None),
        Some(_) => DiagramMsg::Cancel,
        None if held.chooser.is_some() => DiagramMsg::CloseChooser,
        None if held.removing.is_some() => DiagramMsg::KeepDiagram,
        None => return None,
    };
    Some(wrap(message))
}

/// The pictures the screen shows now.
fn wanted(app: &App) -> Vec<String> {
    let ui = &app.notebook;
    let mut sources = Vec::new();
    if ui.diagrams.chooser.is_some() {
        sources.extend(
            Start::ALL
                .iter()
                .filter_map(|s| s.tile())
                .map(str::to_string),
        );
    }
    let page = app.layout == Layout::Notes && ui.shown == Shown::Notes;
    let panel = app.side_tab_on_screen() == Some(SideTab::Notes);
    if let Some(editing) = ui.editing.as_ref().filter(|_| page || panel) {
        sources.extend(editing.diagrams());
    }
    if panel {
        let here = |item: &&HomeTodo| item.note && links::links_pane(app, item, app.focused);
        for item in app.settings.home_todos.iter().filter(here) {
            sources.extend(blocks::diagrams(&item.body));
        }
    }
    sources
}

/// Draws what is on screen and has no picture in these colours yet, off the window's thread. Also redraws the chat in
/// front after the theme changed.
pub(in crate::app) fn settle(app: &mut App) -> Task<Msg> {
    let colors = Colors::now(&app.settings);
    let mut tasks = vec![crate::app::chat_view::recolor(app, colors)];
    if let Some(editor) = app.notebook.diagrams.editor.as_mut() {
        if editor.colors != colors {
            tasks.push(editor.draw(colors));
        }
    }
    let wanted = wanted(app);
    for source in &wanted {
        if app.notebook.diagrams.art.want(colors, source) {
            let text = source.clone();
            let key = source.clone();
            tasks.push(crate::work::perform(
                async move { draw::paint(&text, colors) },
                move |drawn| wrap(DiagramMsg::Kept(colors, key, drawn)),
            ));
        }
    }
    app.notebook.diagrams.art.prune(colors, &wanted);
    Task::batch(tasks)
}

/// A scroll over a text box that is as tall as its words moves the area around it.
pub(super) fn scroll_around(area: &'static str, action: &Action) -> Option<Task<Msg>> {
    let Action::Scroll { lines } = action else {
        return None;
    };
    let by = AbsoluteOffset {
        x: 0.0,
        y: *lines as f32 * LINE,
    };
    Some(operation::scroll_by(Id::new(area), by))
}

fn edit(app: &mut App, goal: Goal, at: Option<(usize, String)>, source: &str) -> Task<Msg> {
    let held = goal_body(app, &goal);
    let mut editor = Draft::new(goal, at.clone(), source);
    let others = match at {
        Some((nth, _)) => blocks::remove(&held, nth),
        None => held,
    };
    let around = blocks::add(&others, "").chars().count();
    editor.room = notebook::BODY_MAX
        .saturating_sub(around)
        .min(draw::SOURCE_MAX);
    let drawing = editor.draw(Colors::now(&app.settings));
    app.notebook.diagrams.chooser = None;
    app.notebook.diagrams.editor = Some(Box::new(editor));
    drawing
}

fn goal_body(app: &App, goal: &Goal) -> String {
    match goal {
        Goal::Into(id) => find(app, id).map_or_else(String::new, |item| item.body.clone()),
        Goal::Fresh => String::new(),
    }
}

fn source_at(app: &App, (id, nth): &Place) -> Option<String> {
    blocks::diagrams(&find(app, id)?.body).into_iter().nth(*nth)
}

fn close(app: &mut App) {
    app.notebook.diagrams.editor = None;
}

/// Writes `body` into the note, unless it would not fit.
fn keep_body(app: &mut App, id: &str, body: String) -> Result<Task<Msg>, &'static str> {
    if body.chars().count() > notebook::BODY_MAX {
        return Err(NO_ROOM);
    }
    let body = notebook::clean_body(&body);
    let saved = change(app, id, |item| HomeTodo {
        body: body.clone(),
        ..item.clone()
    });
    reread(app, id);
    Ok(saved)
}

/// A new note that holds the diagram, shown on the page.
fn fresh(app: &mut App, source: &str) -> Result<Task<Msg>, &'static str> {
    let title = notebook::clean_title(&app.notebook.draft).filter(|title| title != NEW_NOTE);
    let body = blocks::add("", source);
    if body.chars().count() > notebook::BODY_MAX {
        return Err(NO_ROOM);
    }
    let item = HomeTodo {
        text: title.unwrap_or_else(|| UNTITLED.to_string()),
        note: true,
        body,
        project: draft_project(app),
        created_at: now(),
        ..HomeTodo::default()
    };
    let Some((id, saved)) = add(app, item) else {
        return Ok(Task::none());
    };
    app.notebook.draft.clear();
    app.notebook.shown = Shown::Notes;
    reveal(app, &id);
    open(app, Some(&id));
    Ok(saved)
}

/// Puts the editor's text into its note and closes it.
fn done(app: &mut App) -> Task<Msg> {
    let Some(editor) = app.notebook.diagrams.editor.as_ref() else {
        return Task::none();
    };
    let source = editor.source();
    if source.is_empty() {
        return say(app, "Write the diagram first, or press Cancel.".into());
    }
    let (goal, at) = (editor.goal.clone(), editor.at.clone());
    let written = match goal {
        Goal::Fresh => fresh(app, &source),
        Goal::Into(id) => {
            let Some(body) = find(app, &id).map(|item| item.body.clone()) else {
                return say(app, "That note is gone.".into());
            };
            match at {
                Some((_, was)) if was == source => Ok(Task::none()),
                Some((nth, was)) => match blocks::replace(&body, nth, &was, &source) {
                    Some(next) => keep_body(app, &id, next),
                    // Changed from outside meanwhile: the text is kept, at the end.
                    None => keep_body(app, &id, blocks::add(&body, &source)),
                },
                None => keep_body(app, &id, blocks::add(&body, &source))
                    .map(|saved| Task::batch([saved, operation::snap_to_end(Id::new(SHEET))])),
            }
        }
    };
    match written {
        Ok(saved) => {
            close(app);
            saved
        }
        Err(why) => say(app, why.into()),
    }
}

fn say(app: &mut App, words: String) -> Task<Msg> {
    if let Some(editor) = app.notebook.diagrams.editor.as_mut() {
        editor.said = Some(words);
    }
    Task::none()
}

fn remove(app: &mut App, place: Place) -> Task<Msg> {
    app.notebook.diagrams.removing = None;
    let Some(body) = find(app, &place.0).map(|item| item.body.clone()) else {
        return Task::none();
    };
    keep_body(app, &place.0, blocks::remove(&body, place.1)).unwrap_or_else(|why| {
        app.status = why.to_string();
        Task::none()
    })
}

fn editing(app: &mut App, how: impl FnOnce(&mut Draft)) {
    if let Some(editor) = app.notebook.diagrams.editor.as_mut() {
        how(editor);
    }
}

/// Changes the editor's text and draws it again.
fn redraw(app: &mut App, how: impl FnOnce(&mut Draft) -> bool) -> Task<Msg> {
    let colors = Colors::now(&app.settings);
    let Some(editor) = app.notebook.diagrams.editor.as_mut() else {
        return Task::none();
    };
    if how(editor) {
        editor.draw(colors)
    } else {
        Task::none()
    }
}

/// The name of the text field of row `at`.
pub fn row_id(kind: &str, at: usize) -> Id {
    Id::from(format!("diagram-{kind}-{at}"))
}

/// After a row was added: puts the cursor in it, and brings it on screen.
fn to_added(app: &App, change: &RowChange) -> Task<Msg> {
    let held = app.notebook.diagrams.editor.as_ref();
    let Some(Ok(rows)) = held.map(|editor| &editor.rows) else {
        return Task::none();
    };
    let last = |count: usize| count.saturating_sub(1);
    let id = match (rows, change) {
        (Rows::Sequence(rows), RowChange::AddPerson) => {
            return operation::focus(row_id(PERSON, last(rows.people.len())));
        }
        (Rows::Sequence(rows), RowChange::AddMessage | RowChange::AddNote) => {
            row_id(STEP, last(rows.steps.len()))
        }
        (Rows::Flow(rows), RowChange::AddNode) => row_id(NODE, last(rows.nodes.len())),
        _ => return Task::none(),
    };
    Task::batch([operation::focus(id), operation::snap_to_end(Id::new(ROWS))])
}

pub(super) fn update(app: &mut App, message: DiagramMsg) -> Task<Msg> {
    match message {
        DiagramMsg::Choose(goal) => app.notebook.diagrams.chooser = Some(goal),
        DiagramMsg::CloseChooser => app.notebook.diagrams.chooser = None,
        DiagramMsg::Start(start) => {
            let Some(goal) = app.notebook.diagrams.chooser.take() else {
                return Task::none();
            };
            if start == Start::Drawing {
                return crate::app::drawing::start(app, goal);
            }
            let drawing = edit(app, goal, None, start.source());
            editing(app, |editor| editor.simple = start != Start::Text);
            return drawing;
        }
        DiagramMsg::Edit(id, nth) => {
            let Some(source) = source_at(app, &(id.clone(), nth)) else {
                app.status = GONE.to_string();
                return Task::none();
            };
            return edit(app, Goal::Into(id), Some((nth, source.clone())), &source);
        }
        DiagramMsg::Text(action) => {
            let scrolled = scroll_around(CODE, &action);
            return scrolled.unwrap_or_else(|| redraw(app, |editor| editor.typed(action)));
        }
        DiagramMsg::Row(change) => {
            let drawing = redraw(app, |editor| editor.row(&change));
            return Task::batch([drawing, to_added(app, &change)]);
        }
        DiagramMsg::AskBox(at) => editing(app, |editor| editor.removing = at),
        DiagramMsg::Simple(on) => editing(app, |editor| {
            editor.simple = on;
            editor.menu = None;
        }),
        DiagramMsg::Menu(menu) => editing(app, |editor| editor.menu = menu),
        DiagramMsg::Zoom(zoom) => {
            editing(app, |editor| editor.zoom = zoom.map(|z| z.clamp(0.2, 4.0)));
        }
        DiagramMsg::Drawn(run, drawn) => editing(app, |editor| editor.accept(run, drawn)),
        DiagramMsg::Kept(colors, source, drawn) => {
            app.notebook.diagrams.art.put(colors, source, drawn);
        }
        DiagramMsg::Cancel => match app.notebook.diagrams.editor.as_mut() {
            Some(editor) if editor.changed() => editor.leaving = true,
            _ => close(app),
        },
        DiagramMsg::KeepEditing => editing(app, |editor| editor.leaving = false),
        DiagramMsg::Discard => close(app),
        DiagramMsg::Done => return done(app),
        DiagramMsg::Copy => return out(app, None, None),
        DiagramMsg::Save(format) => {
            editing(app, |editor| editor.menu = None);
            return out(app, None, Some(format));
        }
        DiagramMsg::SendTo(index) => return send_to(app, index),
        DiagramMsg::Said(words) => editing(app, |editor| editor.said = words),
        DiagramMsg::CardCopy(place) => return out(app, Some(place), None),
        DiagramMsg::CardSave(place) => return out(app, Some(place), Some(Format::Either)),
        DiagramMsg::CardSaid(place, words) => {
            app.notebook.diagrams.said = words.map(|words| (place, words));
        }
        DiagramMsg::AskRemove(place) => app.notebook.diagrams.removing = Some(place),
        DiagramMsg::KeepDiagram => app.notebook.diagrams.removing = None,
        DiagramMsg::Remove(place) => return remove(app, place),
    }
    Task::none()
}
