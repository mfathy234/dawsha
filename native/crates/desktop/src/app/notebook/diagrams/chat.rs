//! A diagram of the chat kept in the notes: as a new note of the session, or at the end of the session's note.

use super::{blocks, keep_body, links};
use crate::app::notebook::{add as add_item, find, now};
use crate::app::sessions::show_side;
use crate::app::{position, App, Msg};
use crate::home_todos::HomeTodo;
use crate::sessions_prefs::SideTab;
use iced::Task;

/// The pane whose chat the press came from.
fn pane(app: &App) -> Option<usize> {
    let session = app.chat.selected()?;
    position(app, session)
}

fn fresh(app: &mut App, source: &str, index: usize) -> Option<(String, Task<Msg>)> {
    let body = blocks::add("", source);
    if body.chars().count() > crate::notebook::BODY_MAX {
        app.status = super::NO_ROOM.to_string();
        return None;
    }
    let pane = app.panes.get(index)?;
    let item = HomeTodo {
        text: format!("Diagram from {}", pane.name),
        note: true,
        body,
        project: links::pane_project(app, pane.snapshot.session),
        links: links::session_link(app, index).into_iter().collect(),
        created_at: now(),
        ..HomeTodo::default()
    };
    add_item(app, item)
}

/// Keeps `source` in the notes; returns the note it went to.
pub fn add(app: &mut App, source: &str, into: Option<String>) -> (Option<String>, Task<Msg>) {
    let Some(index) = pane(app) else {
        app.status = "That session is not open any more.".to_string();
        return (None, Task::none());
    };
    let Some(id) = into else {
        return fresh(app, source, index)
            .map_or((None, Task::none()), |(id, task)| (Some(id), task));
    };
    let Some(body) = find(app, &id).map(|item| item.body.clone()) else {
        app.status = "That note is gone.".to_string();
        return (None, Task::none());
    };
    match keep_body(app, &id, blocks::add(&body, source)) {
        Ok(saved) => (Some(id), saved),
        Err(why) => {
            app.status = why.to_string();
            (None, Task::none())
        }
    }
}

/// Shows the note in the session's Notes tab.
pub fn open(app: &mut App, id: &str) -> Task<Msg> {
    let shown = show_side(app, SideTab::Notes);
    super::open(app, Some(id));
    shown
}
