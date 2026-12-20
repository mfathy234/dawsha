//! The pull request watch of the agent sessions in the window: the worker's events, the Fix CI prompt typed into a session on
//! click, and the merge-when-green confirm. Reads and writes run on the worker; this module only sends and applies results.

use iced::Task;

use super::{chat, App, Msg};
use crate::pane::{Kind, Pane};
use crate::pr_watch::{spawn, WatchCommand, WatchEvent, WatchWorker};
use crate::pr_watch_ui::{self as pw, Armed, PrWatchMsg};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;

const GH_OVERRIDE: &str = "DAWSHA_GH_COMMAND";
const WORKER_STOPPED: &str = "The pull request watcher has stopped.";

fn key_of(session: SessionId) -> String {
    session.0.to_string()
}

fn watched_panes(app: &App) -> impl Iterator<Item = (&Pane, String)> {
    app.panes
        .iter()
        .filter(|pane| pane.kind != Kind::Shell && !pane.ended())
        .filter_map(|pane| {
            let folder = pane.launch.as_ref()?.cwd.clone();
            (!folder.is_empty()).then_some((pane, folder))
        })
}

fn folder_of(app: &App, key: &str) -> Option<String> {
    watched_panes(app)
        .find(|(pane, _)| key_of(pane.snapshot.session) == key)
        .map(|(_, folder)| folder)
}

fn ensure_worker(app: &mut App) {
    if app.pr_watch.worker.is_some() || app.pr_watch.failure.is_some() {
        return;
    }
    match spawn(std::env::var(GH_OVERRIDE).ok()) {
        Ok(worker) => app.pr_watch.worker = Some(worker),
        Err(error) => app.pr_watch.failure = Some(error),
    }
}

fn send(app: &mut App, command: WatchCommand) {
    let sent = app
        .pr_watch
        .worker
        .as_ref()
        .is_some_and(|worker| worker.send(command));
    if !sent {
        app.status = WORKER_STOPPED.to_string();
    }
}

/// Keeps the watch in step with the sessions, applies what the worker reported, and sends any merge that is now due.
pub(super) fn pr_watch_tick(app: &mut App) -> Task<Msg> {
    ensure_worker(app);
    let sessions: Vec<(String, String)> = watched_panes(app)
        .map(|(pane, folder)| (key_of(pane.snapshot.session), folder))
        .collect();
    let alive: std::collections::BTreeSet<String> =
        sessions.iter().map(|(key, _)| key.clone()).collect();
    pw::forget_missing(&mut app.pr_watch, &alive);
    let targets = sessions
        .iter()
        .map(|(key, folder)| pw::target(key, folder))
        .collect();
    if app.pr_watch.worker.is_some() && !pw::sync_targets(&mut app.pr_watch, targets) {
        app.status = WORKER_STOPPED.to_string();
    }
    let events = app
        .pr_watch
        .worker
        .as_ref()
        .map(WatchWorker::drain)
        .unwrap_or_default();
    let tasks: Vec<Task<Msg>> = events
        .into_iter()
        .map(|event| apply_event(app, event))
        .collect();
    run_due_merges(app);
    Task::batch(tasks)
}

fn apply_event(app: &mut App, event: WatchEvent) -> Task<Msg> {
    match event {
        WatchEvent::Update(update) => {
            if let Some(armed) = pw::apply_update(&mut app.pr_watch, *update) {
                app.status = pw::disarmed_text(armed.number);
            }
            Task::none()
        }
        WatchEvent::Fixed { key, result } => {
            app.pr_watch.fixing.remove(&key);
            match result {
                Ok(message) => send_to_session(app, &key, &message),
                Err(error) => {
                    app.status = error;
                    Task::none()
                }
            }
        }
        WatchEvent::Merged { key: _, result } => {
            app.status = match result {
                Ok(message) | Err(message) => message,
            };
            Task::none()
        }
    }
}

/// Types the Fix CI prompt into the session and sends it, the way the chat box does.
fn send_to_session(app: &mut App, key: &str, message: &str) -> Task<Msg> {
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| !pane.ended() && key_of(pane.snapshot.session) == key)
    else {
        app.status = "That session is gone.".to_string();
        return Task::none();
    };
    let session = pane.snapshot.session;
    let kind = pane.kind;
    let Some(bytes) = crate::chat::composer_bytes(message) else {
        return Task::none();
    };
    app.send(Message::Input { session, bytes });
    app.status = match app.pr_watch.states.get(key) {
        Some(state) => format!(
            "Sent the failed checks of PR #{} to the session.",
            state.number
        ),
        None => "Sent the failed checks to the session.".to_string(),
    };
    chat::submit_later(session, kind)
}

fn run_due_merges(app: &mut App) {
    let due: Vec<(Armed, WatchCommand)> = app
        .pr_watch
        .armed
        .values()
        .filter_map(|armed| {
            pw::merge_command(armed, app.pr_watch.states.get(&armed.key))
                .map(|command| (armed.clone(), command))
        })
        .collect();
    for (armed, command) in due {
        app.pr_watch.armed.remove(&armed.key);
        app.status = format!("Merging PR #{}…", armed.number);
        send(app, command);
    }
}

/// Handles one message from a pane header or the merge confirm.
pub(super) fn pr_watch_update(app: &mut App, message: PrWatchMsg) -> Task<Msg> {
    match message {
        PrWatchMsg::Fix(key) => fix(app, &key),
        PrWatchMsg::AskMerge(key) => ask_merge(app, &key),
        PrWatchMsg::ConfirmMerge => confirm_merge(app),
        PrWatchMsg::CancelAsk => app.pr_watch.ask = None,
        PrWatchMsg::DisarmMerge(key) => {
            app.pr_watch.armed.remove(&key);
        }
    }
    Task::none()
}

fn fix(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    if pw::fix_failed(app.pr_watch.states.get(key)).is_none() {
        app.status = "No check is failing on this pull request.".to_string();
        return;
    }
    if let Some(command) = pw::fix_command(&mut app.pr_watch, key, &folder) {
        send(app, command);
    }
}

fn ask_merge(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    if let Some(state) = app
        .pr_watch
        .states
        .get(key)
        .filter(|state| pw::can_merge(Some(state)))
    {
        app.pr_watch.ask = Some(pw::merge_ask(key, &folder, state));
    }
}

fn confirm_merge(app: &mut App) {
    let Some(ask) = app.pr_watch.ask.take() else {
        return;
    };
    app.status = format!("Dawsha will merge PR #{} once its checks pass.", ask.number);
    app.pr_watch.armed.insert(
        ask.key.clone(),
        Armed {
            key: ask.key,
            folder: ask.folder,
            number: ask.number,
        },
    );
}
