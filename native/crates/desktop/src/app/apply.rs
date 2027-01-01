//! Applies the supervisor's messages to the panes: snapshots, deltas, exits and status notes.

use super::panes::resize_all;
use super::{position, App, Msg};
use crate::pane::{kind_of, name_panes, Kind, Pane};
use dawsha_core::message::{Message, TerminalEventData};
use dawsha_supervisor::pane_env::Launch;
use iced::Task;
use std::time::{Duration, Instant};

/// What one frame may spend on the supervisor's messages before the rest waits for the next.
const BUDGET: Duration = Duration::from_millis(2);

pub(super) fn drain(app: &mut App) -> Task<Msg> {
    drain_output(app).1
}

/// How long this drain may take: each frame that left messages behind doubles it, and the third
/// reads them all, so output never falls further behind. A hidden window reads all at once.
fn budget(app: &App) -> Option<Duration> {
    (crate::wake::seen(app) && app.drains_behind < 3).then(|| BUDGET * (1 << app.drains_behind))
}

/// Applies the messages that arrived, as far as the frame's budget goes. The first value is true
/// when only terminal text changed: no pane, chat or layout did.
pub(super) fn drain_output(app: &mut App) -> (bool, Task<Msg>) {
    if app.link.is_none() {
        return (true, Task::none());
    }
    let budget = budget(app);
    let began = Instant::now();
    let mut behind = false;
    let mut text_only = true;
    let mut changed = false;
    let mut tasks = Vec::new();
    let mut ended_sessions = std::collections::HashSet::new();
    let mut started_keys = std::collections::HashMap::new();
    let mut full_answer = false;
    while let Some(message) = app
        .link
        .as_ref()
        .and_then(|link| link.inbox.try_recv().ok())
    {
        let text = matches!(message, Message::Delta(_) | Message::Links { .. });
        text_only &= text;
        full_answer |= matches!(
            message,
            Message::Welcome { generation } if generation & dawsha_core::message::FEATURES != 0
        );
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
        let Some(message) = super::term_tools::take(app, message, &mut tasks) else {
            continue;
        };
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
            super::pip_play::command_ended(app, &command, exit_code);
            super::away_card::command_ended(app, session, &command, exit_code);
            tasks.push(super::terminal::completed(
                app,
                session,
                exit_code,
                duration_ms,
                command.clone(),
                folder.clone(),
            ));
            tasks.push(super::shell_history::command_finished(
                session, command, folder,
            ));
        }
        // Only between lines of output: the supervisor's answer and the panes it lists are read whole.
        if text && !full_answer && budget.is_some_and(|budget| began.elapsed() >= budget) {
            behind = true;
            break;
        }
    }
    if behind {
        app.drains_behind = app.drains_behind.saturating_add(1);
        crate::wake::printed();
    } else {
        app.drains_behind = 0;
    }
    if changed {
        name_panes(&mut app.panes);
        resize_all(app);
    }
    prune_session_baselines(app, &ended_sessions, &started_keys);
    super::term_tools::sync(app);
    let current = app.link.as_ref().is_some_and(|link| link.current_protocol);
    if full_answer || !current {
        tasks.push(super::restore::answered(app, current));
    }
    (text_only && current, Task::batch(tasks))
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
    match &message {
        Message::Delta(delta) => app.printed_by(delta.session),
        Message::Links { session, .. } => app.printed_by(*session),
        _ => app.redraw.all = true,
    }
    if super::drawer::take(app, &message) {
        return false;
    }
    super::agent_ui::observe(app, &message);
    match message {
        Message::Snapshot(snapshot) => match position(app, snapshot.session) {
            Some(i) => {
                let session = snapshot.session;
                let printed = has_text(&snapshot.lines);
                app.panes[i].snapshot = snapshot;
                if printed {
                    super::ask::output(app, session);
                }
                // A redraw starts without links; the supervisor sends the ones still on screen next.
                app.panes[i].links.clear();
                app.panes[i].images.clear();
                crate::remote::screen_changed(app, session);
            }
            None => {
                let session = snapshot.session;
                let printed = has_text(&snapshot.lines);
                let kind = app
                    .commands
                    .get(&snapshot.session)
                    .map_or(Kind::Shell, |c| kind_of(c));
                let launch = app.launches.remove(&snapshot.session);
                if let Some(launch) = launch.as_ref() {
                    crate::remote::session_started(app, snapshot.session, kind, &launch.cwd);
                }
                let mut pane = Pane::new(snapshot, kind);
                pane.launch = launch;
                pane.folder = app.settings.folder.clone();
                pane.account = app.own.coming.remove(&session);
                pane.baseline = app
                    .settings
                    .session_baselines
                    .get(&pane.launch.as_ref().map_or_else(String::new, |launch| {
                        super::files::scm::baseline_key(pane.snapshot.session, launch.started_at)
                    }))
                    .and_then(dawsha_git::sanitize_baseline);
                let focused = app.panes.get(app.focused).map(|p| p.snapshot.session);
                super::knowledge_agents::pin(app, &mut pane);
                app.panes.push(pane);
                app.focused = app.panes.len() - 1;
                super::quiet::appeared(app, kind);
                super::care::restore(app, app.focused);
                super::ask::appeared(app, app.focused);
                if printed {
                    super::ask::output(app, session);
                }
                super::tabs::appeared(app, session);
                if !super::account_resume::adopt(app, focused) {
                    super::agent_open::pane_appeared(app, session, focused);
                }
                super::orchestrator::launch::appeared(app, session, focused);
                super::restore::appeared(app, session);
                super::resume_picker::take_place(app, session);
                super::start_chat::appeared(app, session);
                return true;
            }
        },
        Message::Delta(delta) => {
            super::ask::output(app, delta.session);
            if let Some(i) = position(app, delta.session) {
                app.panes[i].output_at = std::time::Instant::now();
                let known = &mut app.panes[i].snapshot;
                // A supervisor from an older build resizes without saying so.
                let lowest = delta.rows.iter().map(|(row, _)| *row).max();
                let lowest = lowest.unwrap_or(0).max(delta.cursor.row);
                known.rows = known.rows.max(lowest.saturating_add(1));
                known.cols = known.cols.max(delta.cursor.col);
                if known.apply_in_place(&delta).is_err() {
                    known.seq = delta.seq;
                }
                crate::remote::screen_changed(app, delta.session);
            }
        }
        Message::Links { session, links } => {
            if let Some(i) = position(app, session) {
                let (images, links) = links
                    .into_iter()
                    .partition(|link| link.url.starts_with(dawsha_terminal::screen::IMAGE_SCHEME));
                app.panes[i].links = links;
                // They come after the screen they belong to, which may have been looked through already.
                app.file_link_pane_seq.remove(&session);
                app.panes[i].images = images;
            }
        }
        Message::Exit { session, code } => {
            app.remote_managed_sessions.remove(&session);
            app.term.mouse.remove(&session);
            app.terminal_progress.remove(&session);
            super::taskbar::progress_changed(app);
            let key = session.0.to_string();
            if app.pr_watch.tidying.contains_key(&key) {
                app.pr_watch.exited.insert(key);
            }
            if let Some(i) = position(app, session) {
                app.panes[i].exit = Some(code);
            }
            super::ask::ended(app, session);
        }
        Message::ClaudeHome { session, folder } => {
            super::own_account::told(app, session, &folder);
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
                Some(i) => {
                    let kind = app.panes[i].kind;
                    crate::remote::session_started(app, session, kind, &launch.cwd);
                    app.panes[i].launch = Some(launch);
                    let mut pane = app.panes.remove(i);
                    super::knowledge_agents::pin(app, &mut pane);
                    app.panes.insert(i, pane);
                    app.panes[i].baseline = app
                        .settings
                        .session_baselines
                        .get(&super::files::scm::baseline_key(session, started_at))
                        .and_then(dawsha_git::sanitize_baseline);
                    super::care::restore(app, i);
                    super::account_resume::started(app, session, started_at);
                }
                None => {
                    app.launches.insert(session, launch);
                }
            }
        }
        Message::SpawnAskResult { request, session } => {
            if !super::restore::spawned(app, request, session) {
                super::ask::spawned(app, request, session);
                super::tabs::spawned(app, request, session);
                super::automation::spawned(app, request, session);
                super::orchestrator::spawned(app, request, session);
            }
        }
        Message::MouseMode { session, mode } => {
            if mode == dawsha_core::message::MouseMode::Off {
                app.term.mouse.remove(&session);
            } else {
                app.term.mouse.insert(session, mode);
            }
        }
        Message::Scrolled { session, offset } => {
            if let Some(i) = position(app, session) {
                app.panes[i].offset = offset;
                super::live_tail::scrolled(app, i);
                super::term_tools::scrolled(app, session, offset);
            }
        }
        Message::Notice { text } => {
            super::account_resume::start_refused(app, &text);
            app.status = text;
        }
        Message::Recordings { entries } => {
            super::recordings::set_entries(app, entries);
            super::palette::recordings_arrived(app);
        }
        Message::Deleted { removed } => {
            if app.panel.recordings.delete_all_pending {
                let Some(expected) = app.panel.recordings.delete_all_expected else {
                    app.panel.recordings.delete_all_pending = false;
                    app.send(Message::ListRecordings);
                    return false;
                };
                match usize::try_from(removed) {
                    Ok(removed) => {
                        super::recordings::delete_all_finished(app, expected, Ok(removed))
                    }
                    Err(_) => super::recordings::delete_all_finished(
                        app,
                        expected,
                        Err("The deleted recording count could not be checked.".into()),
                    ),
                }
            } else {
                app.send(Message::ListRecordings);
            }
        }
        Message::RecordingPaused { session, paused } => {
            if let Some(paused) = paused {
                let was = app.recording_paused.insert(session, paused);
                // The state each session is in when the window connects is no news.
                if paused && was != Some(true) {
                    app.status = "Recording paused for this terminal.".into();
                } else if !paused && was == Some(true) {
                    app.status = "Recording resumed.".into();
                }
            } else {
                // Said for every unrecorded session when the window connects, so it is no news.
                app.recording_paused.remove(&session);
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
                super::taskbar::progress_changed(app);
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
                    if app.panes[index].kind == Kind::Shell {
                        if let Some(launch) = app.panes[index].launch.as_mut() {
                            launch.cwd = folder;
                        }
                    }
                }
            }
        },
        Message::Bye => {
            app.link = None;
            super::restore::release(app);
            app.status = "This window was replaced by a newer Dawsha window.".into();
        }
        _ => {}
    }
    false
}

fn has_text(lines: &[String]) -> bool {
    lines.iter().any(|line| !line.trim().is_empty())
}
