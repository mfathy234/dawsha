//! Applies the supervisor's messages to the panes: snapshots, deltas, exits and status notes.

use super::panes::resize_all;
use super::{position, App};
use crate::pane::{kind_of, name_panes, Kind, Pane};
use dawsha_core::message::Message;
use dawsha_supervisor::pane_env::Launch;

pub(super) fn drain(app: &mut App) {
    let Some(link) = app.link.as_ref() else {
        return;
    };
    let messages: Vec<Message> = link.inbox.try_iter().collect();
    let mut changed = false;
    for message in messages {
        changed |= apply(app, message);
    }
    if changed {
        name_panes(&mut app.panes);
        resize_all(app);
    }
}

/// Applies one message from the supervisor; returns true when the set of panes changed.
pub fn apply(app: &mut App, message: Message) -> bool {
    match message {
        Message::Snapshot(snapshot) => match position(app, snapshot.session) {
            Some(i) => app.panes[i].snapshot = snapshot,
            None => {
                let kind = app
                    .commands
                    .get(&snapshot.session)
                    .map_or(Kind::Shell, |c| kind_of(c));
                let launch = app.launches.remove(&snapshot.session);
                let mut pane = Pane::new(snapshot, kind);
                pane.launch = launch;
                app.panes.push(pane);
                app.focused = app.panes.len() - 1;
                return true;
            }
        },
        Message::Delta(delta) => {
            if let Some(i) = position(app, delta.session) {
                match app.panes[i].snapshot.apply(&delta) {
                    Ok(next) => app.panes[i].snapshot = next,
                    Err(_) => app.panes[i].snapshot.seq = delta.seq,
                }
            }
        }
        Message::Exit { session, code } => {
            if let Some(i) = position(app, session) {
                app.panes[i].exit = Some(code);
            }
        }
        Message::Info { session, command } => {
            if let Some(i) = position(app, session) {
                app.panes[i].kind = kind_of(&command);
            }
            app.commands.insert(session, command);
            return true;
        }
        Message::Started {
            session,
            pid,
            started_at,
            cwd,
        } => {
            let launch = Launch {
                pid,
                started_at,
                cwd,
            };
            match position(app, session) {
                Some(i) => app.panes[i].launch = Some(launch),
                None => {
                    app.launches.insert(session, launch);
                }
            }
        }
        Message::Scrolled { session, offset } => {
            if let Some(i) = position(app, session) {
                app.panes[i].offset = offset;
            }
        }
        Message::Notice { text } => app.status = text,
        Message::Recordings { entries } => app.panel.recordings.entries = Some(entries),
        Message::Deleted { removed } => {
            if app.panel.recordings.delete_all_pending {
                match usize::try_from(removed) {
                    Ok(removed) => super::recordings::delete_all_finished(app, Ok(removed)),
                    Err(_) => super::recordings::delete_all_finished(
                        app,
                        Err("The supervisor returned an invalid recording count.".into()),
                    ),
                }
            } else {
                app.send(Message::ListRecordings);
            }
        }
        Message::Bye => {
            app.link = None;
            app.status = "This window was replaced by a newer Dawsha Native window.".into();
        }
        _ => {}
    }
    false
}
