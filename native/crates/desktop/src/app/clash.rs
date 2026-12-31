//! Two agents, one file: keeping the warnings fresh, and what the person presses.

use super::{App, Msg};
use crate::clash::{Ask, Open};
use crate::pane::{Kind, Pane};
use iced::Task;
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum ClashMsg {
    /// Both changes to `key`, seen from the pane of `from`.
    Open {
        key: String,
        from: u64,
        other: u64,
    },
    Close,
    /// Sends the other agent one message.
    Wait,
    /// No more warnings about the file today.
    Quiet,
    ShowAgain,
}

fn live(app: &App, session: u64) -> bool {
    app.panes
        .iter()
        .any(|pane| pane.snapshot.session.0 == session && !pane.ended())
}

/// Reads what was found, and asks again when it is time.
pub(super) fn tick(app: &mut App, now: Instant) {
    if !app.settings.warn_shared_file {
        app.clash.clear();
        return;
    }
    app.clash.receive();
    if app
        .clash
        .found
        .iter()
        .any(|found| found.sides.iter().any(|side| !live(app, side.session)))
    {
        let mut found = std::mem::take(&mut app.clash.found);
        found.retain(|found| found.sides.iter().all(|side| live(app, side.session)));
        app.clash.set(found);
    }
    if !app.clash.due(now) {
        return;
    }
    let asks: Vec<Ask> = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(|pane| {
            Some(Ask {
                session: pane.snapshot.session.0,
                request: super::session::request_for(pane)?,
            })
        })
        .collect();
    if asks.len() < 2 {
        app.clash.clear();
        return;
    }
    let Some(homes) = app.locations.sessions.clone() else {
        return;
    };
    if let Err(error) = app.clash.ask(&homes, asks, now) {
        app.status = error;
    }
}

/// What a session is called beside another: its agent, or its name when both run the same one.
pub(crate) fn other_name(app: &App, pane: &Pane, other: u64) -> String {
    let Some(found) = app.panes.iter().find(|p| p.snapshot.session.0 == other) else {
        return "another session".to_string();
    };
    if found.kind == pane.kind {
        app.shown_name(found).into_owned()
    } else {
        agent_name(found.kind).to_string()
    }
}

pub(crate) fn agent_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Claude => "Claude",
        other => other.label(),
    }
}

fn ask_to_wait(app: &mut App) -> Task<Msg> {
    let Some((open, found)) = app.clash.opened() else {
        return Task::none();
    };
    let (key, file) = (found.key.clone(), found.shown.clone());
    let (from, other) = (open.from, open.other);
    let at = |session: u64| {
        app.panes
            .iter()
            .position(|p| p.snapshot.session.0 == session)
    };
    let (Some(mine), Some(theirs)) = (at(from), at(other)) else {
        return Task::none();
    };
    let name = app
        .panes
        .get(mine)
        .map(|pane| app.shown_name(pane).into_owned())
        .unwrap_or_default();
    let message = format!(
        "Please wait before you change {file} again. {name} is working on it. When that is done, read the file again."
    );
    match super::pr_watch::type_into_pane(app, theirs, &message) {
        Some(task) => {
            app.clash.asked_to_wait(&key, other);
            app.clash.note = None;
            task
        }
        None => {
            app.clash.note = Some(app.status.clone());
            Task::none()
        }
    }
}

pub(super) fn update(app: &mut App, message: ClashMsg) -> Task<Msg> {
    match message {
        ClashMsg::Open { key, from, other } => {
            app.clash.note = None;
            app.clash.open = Some(Open { key, from, other });
        }
        ClashMsg::Close => app.clash.open = None,
        ClashMsg::Wait => return ask_to_wait(app),
        ClashMsg::Quiet => {
            if let Some(key) = app.clash.open.as_ref().map(|open| open.key.clone()) {
                app.clash.put_away(&key);
            }
        }
        ClashMsg::ShowAgain => {
            if let Some(key) = app.clash.open.as_ref().map(|open| open.key.clone()) {
                app.clash.show_again(&key);
            }
        }
    }
    Task::none()
}
