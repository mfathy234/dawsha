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
    let mut ended_sessions = std::collections::HashSet::new();
    let mut started_keys = std::collections::HashMap::new();
    for message in messages {
        let started = match &message {
            Message::Started {
                session,
                started_at,
                cwd,
                ..
            } => Some((*session, *started_at, cwd.clone())),
            _ => None,
        };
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
        if let Message::Exit { session, .. } = &message {
            ended_sessions.insert(session.0.to_string());
        }
        if let Some((session, started_at, _)) = started.as_ref() {
            started_keys.insert(
                session.0.to_string(),
                super::files::scm::baseline_key(*session, *started_at),
            );
        }
        changed |= apply(app, message);
        if let Some((session, started_at, folder)) =
            started.filter(|(session, started_at, folder)| {
                !folder.is_empty()
                    && *started_at >= app.started_unix_ms
                    && !app
                        .settings
                        .session_baselines
                        .contains_key(&super::files::scm::baseline_key(*session, *started_at))
            })
        {
            tasks.push(super::files::scm::record_session_baseline(
                session, started_at, folder,
            ));
        }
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
    prune_session_baselines(app, &ended_sessions, &started_keys);
    Task::batch(tasks)
}

fn prune_session_baselines(
    app: &mut App,
    ended_sessions: &std::collections::HashSet<String>,
    started_keys: &std::collections::HashMap<String, String>,
) {
    if ended_sessions.is_empty() && started_keys.is_empty() {
        return;
    }
    crate::app::prefs::change_settings(app, |settings| {
        settings.session_baselines.retain(|key, _| {
            let Some((session, _)) = key.split_once(':') else {
                return false;
            };
            !ended_sessions.contains(session)
                && started_keys
                    .get(session)
                    .is_none_or(|current_key| current_key == key)
        });
    });
}

/// Applies one message from the supervisor; returns true when the set of panes changed.
pub fn apply(app: &mut App, message: Message) -> bool {
    match message {
        Message::Snapshot(snapshot) => {
            let incoming_session = snapshot.session;
            let has_output = snapshot.lines.iter().any(|line| !line.trim().is_empty());
            match position(app, incoming_session) {
                Some(i) => {
                    app.panes[i].snapshot = snapshot;
                    note_ask_output(app, incoming_session, has_output);
                }
                None => {
                    let kind = app
                        .commands
                        .get(&snapshot.session)
                        .map_or(Kind::Shell, |c| kind_of(c));
                    let launch = app.launches.remove(&snapshot.session);
                    let mut pane = Pane::new(snapshot, kind);
                    pane.launch = launch;
                    pane.baseline = app
                        .settings
                        .session_baselines
                        .get(&pane.launch.as_ref().map_or_else(String::new, |launch| {
                            super::files::scm::baseline_key(
                                pane.snapshot.session,
                                launch.started_at,
                            )
                        }))
                        .and_then(dawsha_git::sanitize_baseline);
                    app.panes.push(pane);
                    app.focused = app.panes.len() - 1;
                    if app.ask_prompt.is_some()
                        && (app.ask_launching || app.ask_session.is_some())
                        && app.ask_session != Some(incoming_session)
                    {
                        clear_ask(app);
                    } else {
                        note_ask_output(app, incoming_session, has_output);
                    }
                    return true;
                }
            }
        }
        Message::Delta(delta) => {
            note_ask_output(app, delta.session, true);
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
            if app.ask_session == Some(session) {
                clear_ask(app);
                app.status = "The new agent session closed before the question was added.".into();
            }
        }
        Message::Info { session, command } => {
            if let Some(i) = position(app, session) {
                app.panes[i].kind = kind_of(&command);
            }
            app.commands.insert(session, command);
            return true;
        }
        Message::SpawnAskResult { request, session } => {
            if app.ask_request == Some(request) {
                if let Some(session) = session {
                    app.ask_launching = false;
                    app.ask_session = Some(session);
                    app.ask_wait = Some(super::AskSessionWait {
                        request,
                        session,
                        started: std::time::Instant::now(),
                        first_output: None,
                        last_output: None,
                    });
                } else {
                    clear_ask(app);
                    app.status = "The agent session could not be started.".into();
                }
            }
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
                Some(i) => {
                    app.panes[i].launch = Some(launch);
                    app.panes[i].baseline = app
                        .settings
                        .session_baselines
                        .get(&super::files::scm::baseline_key(session, started_at))
                        .and_then(dawsha_git::sanitize_baseline);
                }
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
        Message::Deleted { .. } => app.send(Message::ListRecordings),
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

fn note_ask_output(app: &mut App, session: dawsha_core::ids::SessionId, has_output: bool) {
    if !has_output {
        return;
    }
    let Some(wait) = app.ask_wait.as_mut() else {
        return;
    };
    if wait.session != session || app.ask_request != Some(wait.request) {
        return;
    }
    let now = std::time::Instant::now();
    if wait.first_output.is_none() {
        wait.first_output = Some(now);
    }
    wait.last_output = Some(now);
}

fn clear_ask(app: &mut App) {
    app.ask_prompt = None;
    app.ask_request = None;
    app.ask_launching = false;
    app.ask_session = None;
    app.ask_wait = None;
    app.ask_folder = None;
}
