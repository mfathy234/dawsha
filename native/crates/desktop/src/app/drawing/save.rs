//! Done: the file is written first, then the note takes its block.

use super::{notebook, App, DrawingMsg, Msg, Open};
use crate::drawing::block::{self, Block};
use crate::drawing::lifecycle;
use crate::drawing::model::{Shape, NAME_MAX};
use crate::drawing::store::{self, Saved, VERSION};
use crate::home_todos::{self as todos, HomeTodo};
use crate::notebook as data;
use iced::Task;

fn now() -> i64 {
    crate::services::now_millis()
}

/// The note as it would be once Done: its id, its words and when it was made.
fn placed(app: &App, open: &Open, block: &Block, old: &str) -> Result<(String, i64), String> {
    let created = now();
    let notes = app.settings.home_todos.iter().filter(|t| t.note).count();
    if open.note.is_none() && notes >= data::NOTES_MAX {
        return Err("The list of notes is full. Delete some, then press Done again.".to_string());
    }
    let found = open.note.as_deref().and_then(|id| notebook::find(app, id));
    let (note, body) = match (&open.note, found) {
        (Some(_), Some(item)) => (item.id.clone(), block::put(&item.body, old, block)),
        (Some(_), None) => return Err("That note is not there any more.".to_string()),
        (None, _) => (
            todos::fresh_id(&app.settings.home_todos, created),
            block::render(block),
        ),
    };
    match body.chars().count() > data::BODY_MAX {
        true => Err("This note is full. Make room in it, then press Done again.".to_string()),
        false => Ok((note, created)),
    }
}

fn words_of(open: &Open) -> Vec<String> {
    open.editor
        .items()
        .iter()
        .filter_map(|item| match &item.mark().shape {
            Shape::Words { s, .. } => Some(s.clone()),
            _ => None,
        })
        .collect()
}

pub(super) fn done(app: &mut App) -> Task<Msg> {
    let Some(mut open) = app.drawing.open.take() else {
        return Task::none();
    };
    open.editor.finish_words();
    let task = write(app, &mut open);
    app.drawing.open = Some(open);
    task
}

/// Writes the file away from the window; the note changes only once it is written.
fn write(app: &App, open: &mut Open) -> Task<Msg> {
    let name = match block::one_line(&open.editor.name, NAME_MAX) {
        name if name.is_empty() => "Drawing".to_string(),
        name => name,
    };
    let old = open.id.clone().unwrap_or_default();
    let keep = open.id.as_ref().filter(|id| {
        let note = open.note.as_deref().unwrap_or_default();
        !lifecycle::must_copy(&app.settings.home_todos, note, id, &open.owner)
    });
    let block = Block {
        id: keep.cloned().unwrap_or_else(store::new_id),
        name,
        words: words_of(open),
    };
    let (note, created) = match placed(app, open, &block, &old) {
        Ok(placed) => placed,
        Err(why) => {
            open.editor.said = Some(why);
            return Task::none();
        }
    };
    let saved = Saved {
        version: VERSION,
        note: note.clone(),
        name: block.name.clone(),
        items: open
            .editor
            .items()
            .iter()
            .map(|i| i.mark().clone())
            .collect(),
    };
    open.busy = true;
    let number = open.number;
    let id = block.id.clone();
    crate::work::perform(
        async move { store::save(&store::folder(), &id, &saved) },
        move |result| {
            Msg::Drawing(DrawingMsg::Written {
                number,
                note,
                created,
                old,
                block,
                result,
            })
        },
    )
}

/// The file is written: the note takes its block and the editor closes.
pub(super) fn written(
    app: &mut App,
    number: u64,
    (note, created, old): (String, i64, String),
    block: Block,
    result: Result<(), store::Fault>,
) -> Task<Msg> {
    let Some(open) = app.drawing.open.as_mut().filter(|o| o.number == number) else {
        return Task::none();
    };
    open.busy = false;
    if let Err(fault) = result {
        open.editor.said = Some(fault.to_string());
        return Task::none();
    }
    let next = match open.note {
        Some(_) => data::changed(&app.settings.home_todos, &note, now(), |item| HomeTodo {
            body: block::put(&item.body, &old, &block),
            ..item.clone()
        }),
        None => todos::put(
            &app.settings.home_todos,
            HomeTodo {
                text: data::clean_title(&app.notebook.draft).unwrap_or_else(|| block.name.clone()),
                note: true,
                body: block::render(&block),
                project: open.project.clone(),
                created_at: created,
                ..HomeTodo::default()
            },
        ),
    };
    if open.note.is_none() && next == app.settings.home_todos {
        open.editor.said = Some("The note could not take the drawing.".to_string());
        return Task::none();
    }
    let fresh = open.note.is_none();
    app.drawing.open = None;
    app.drawing.art.forget(&format!("{}|", block.id));
    let task = notebook::commit(app, next);
    if fresh {
        app.notebook.draft.clear();
        app.notebook.shown = notebook::Shown::Notes;
        notebook::reveal(app, &note);
        notebook::open(app, Some(&note));
    } else {
        notebook::reread(app, &note);
    }
    task
}
