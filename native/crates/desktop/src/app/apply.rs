//! Applies the supervisor's messages to the panes: snapshots, deltas, exits and status notes.

use super::panes::resize_all;
use super::{position, App, Msg};
use crate::pane::{kind_of, name_panes, Kind, Pane};
use dawsha_core::message::{Message, TerminalEventData};
use dawsha_supervisor::pane_env::Launch;
use iced::Task;

pub(super) fn drain(app: &mut App) -> Task<Msg> {
    let Some(link) = app.link.as_ref() else {
        return Task::none();
    };
    let messages: Vec<Message> = link.inbox.try_iter().collect();
    let mut changed = false;
    let mut tasks = Vec::new();
    for message in messages {
        let finished = match &message {
            Message::TerminalEvent {
                session,
                event:
                    TerminalEventData::CommandFinished {
                        exit_code,
                        duration_ms,
                        command,
                        folder,
                    },
            } => Some((
                *session,
                *exit_code,
                *duration_ms,
                command.clone(),
                folder.clone(),
            )),
            _ => None,
        };
        changed |= apply(app, message);
        if let Some((session, exit_code, duration_ms, command, folder)) = finished {
            tasks.push(super::terminal::completed(
                app,
                session,
                exit_code,
                duration_ms,
                command,
                folder,
            ));
        }
    }
    if changed {
        name_panes(&mut app.panes);
        resize_all(app);
    }
    Task::batch(tasks)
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
        Message::Recordings { entries } => super::recordings::set_entries(app, entries),
        Message::Deleted { removed } => {
            if app.panel.recordings.delete_all_pending {
                let Some(expected) = app.panel.recordings.delete_all_expected else {
                    app.panel.recordings.delete_all_pending = false;
                    app.status = "The delete confirmation expired before the reply arrived.".into();
                    return false;
                };
                match usize::try_from(removed) {
                    Ok(removed) => {
                        super::recordings::delete_all_finished(app, expected, Ok(removed))
                    }
                    Err(_) => super::recordings::delete_all_finished(
                        app,
                        expected,
                        Err("The supervisor returned an invalid recording count.".into()),
                    ),
                }
            } else {
                app.send(Message::ListRecordings);
            }
        }
        Message::RecordingPaused { session, paused } => {
            if let Some(paused) = paused {
                app.recording_paused.insert(session, paused);
                app.status = if paused {
                    "Recording paused for this terminal.".into()
                } else {
                    "Recording resumed.".into()
                };
            } else {
                app.status = "This session is not being recorded.".into();
            }
        }
        Message::RecordingTitleResult {
            session,
            title,
            error,
        } => {
            if let Some(error) = error {
                app.status = error;
            } else {
                if let Some(replay) = app
                    .recording_replay
                    .as_mut()
                    .filter(|replay| crate::recordings::session_id(&replay.id) == Some(session))
                {
                    replay.title = title.clone();
                }
                if let Some(entries) = app.panel.recordings.entries.as_mut() {
                    if let Some(entry) = entries
                        .iter_mut()
                        .find(|entry| crate::recordings::session_id(&entry.id) == Some(session))
                    {
                        entry.title = title;
                    }
                }
                app.status = "Recording title saved.".into();
            }
        }
        Message::TerminalEvent { session, event } => match event {
            TerminalEventData::Progress { state, percent } => {
                if state == 0 {
                    app.terminal_progress.remove(&session);
                } else {
                    app.terminal_progress.insert(session, (state, percent));
                }
            }
            TerminalEventData::CommandFinished {
                exit_code,
                duration_ms,
                command,
                folder,
            } => {
                app.finished_commands.push(super::FinishedCommand {
                    session,
                    command,
                    folder,
                    exit_code,
                    duration_ms,
                });
                if app.finished_commands.len() > 32 {
                    app.finished_commands.remove(0);
                }
            }
            TerminalEventData::Directory(folder) => {
                if let Some(index) = position(app, session) {
                    if let Some(launch) = app.panes[index].launch.as_mut() {
                        launch.cwd = folder;
                    }
                }
            }
        },
        Message::Bye => {
            app.link = None;
            app.status = "This window was replaced by a newer Dawsha Native window.".into();
        }
        _ => {}
    }
    false
}
