//! The pull request watch of the agent sessions in the window: the worker's events, the Fix CI prompt typed into a session on
//! click, and the merge-when-green confirm. Reads and writes run on the worker; this module only sends and applies results.

use iced::Task;

use super::{chat, prefs::change_settings, App, Msg};
use crate::notify_toast;
use crate::pane::{Kind, Pane, STATUS_TAIL_ROWS};
use crate::pr_watch::{spawn, WatchCommand, WatchEvent, WatchWorker};
use crate::pr_watch_ui::{self as pw, Armed, PrWatchMsg, TidyAsk};
use crate::prompt_guard;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_devops::watch::WatchState;
use dawsha_status::rules::RuleState;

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

fn last_segment(folder: &str) -> &str {
    folder
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
}

/// The sentence for a session that the typed text cannot go into, or None when it may take the text.
pub(super) fn refusal_of(pane: &Pane) -> Option<String> {
    let agent = pane.kind.agent().unwrap_or("shell");
    let start = pane.snapshot.lines.len().saturating_sub(STATUS_TAIL_ROWS);
    let tail = pane.snapshot.lines[start..].join("\n");
    prompt_guard::refusal(
        &pane.name,
        agent,
        pane.ended(),
        pane.activity == Some(RuleState::Blocked),
        &tail,
    )
}

/// Types text into the pane at `index` and submits it, the way the chat box does. A refused pane keeps the text and shows
/// the reason; None means nothing was typed.
pub(super) fn type_into_pane(app: &mut App, index: usize, text: &str) -> Option<Task<Msg>> {
    let pane = app.panes.get(index)?;
    if let Some(refusal) = refusal_of(pane) {
        app.status = refusal;
        return None;
    }
    let session = pane.snapshot.session;
    let kind = pane.kind;
    let bytes = crate::chat::composer_bytes(text)?;
    app.send(Message::Input { session, bytes });
    Some(chat::submit_later(session, kind))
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
            let toast = notice_task(app, &update.key, update.state.as_ref());
            let tidy = update
                .state
                .as_ref()
                .map(|state| tidy_after_update(app, &update.key, state))
                .unwrap_or_else(Task::none);
            if let Some(armed) = pw::apply_update(&mut app.pr_watch, *update) {
                app.status = pw::disarmed_text(armed.number);
            }
            Task::batch([toast, tidy])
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

/// The toast for a pull request whose phase changed, when the window's notifications setting is on.
fn notice_task(app: &App, key: &str, state: Option<&WatchState>) -> Task<Msg> {
    let (Some(state), Some(before), Ok(session)) =
        (state, app.pr_watch.states.get(key), key.parse::<u64>())
    else {
        return Task::none();
    };
    if !app.settings.notify_needs {
        return Task::none();
    }
    let project = folder_of(app, key).unwrap_or_default();
    let attribution = last_segment(&project).to_string();
    let Some(text) = pw::notice_text(Some(&before.phase), state, &attribution) else {
        return Task::none();
    };
    Task::perform(
        async move { notify_toast::show(&text, false, session, None) },
        Msg::Notified,
    )
}

/// Types the Fix CI prompt into the session and sends it. A session that refuses it keeps the prompt and shows why.
fn send_to_session(app: &mut App, key: &str, message: &str) -> Task<Msg> {
    let Some(index) = app
        .panes
        .iter()
        .position(|pane| !pane.ended() && key_of(pane.snapshot.session) == key)
    else {
        app.status = "That session is gone.".to_string();
        return Task::none();
    };
    let Some(task) = type_into_pane(app, index, message) else {
        return Task::none();
    };
    app.status = match app.pr_watch.states.get(key) {
        Some(state) => format!(
            "Sent the failed checks of PR #{} to the session.",
            state.number
        ),
        None => "Sent the failed checks to the session.".to_string(),
    };
    task
}

fn run_due_merges(app: &mut App) {
    let due: Vec<(Armed, WatchCommand)> = app
        .pr_watch
        .armed
        .values()
        .filter_map(|armed| {
            let tried = app.pr_watch.tried.get(&armed.key).map(String::as_str);
            pw::merge_command(armed, app.pr_watch.states.get(&armed.key), tried)
                .map(|command| (armed.clone(), command))
        })
        .collect();
    for (armed, command) in due {
        if let Some(head) = app
            .pr_watch
            .states
            .get(&armed.key)
            .map(|state| state.head_sha.clone())
        {
            app.pr_watch.tried.insert(armed.key.clone(), head);
        }
        app.status = format!("Merging PR #{}…", armed.number);
        send(app, command);
    }
}

/// Handles one message from a pane header or the merge confirm.
pub(super) fn pr_watch_update(app: &mut App, message: PrWatchMsg) -> Task<Msg> {
    match message {
        PrWatchMsg::Refresh(key) => refresh_one(app, &key),
        PrWatchMsg::Fix(key) => fix(app, &key),
        PrWatchMsg::AskMerge(key) => ask_merge(app, &key),
        PrWatchMsg::ConfirmMerge => confirm_merge(app),
        PrWatchMsg::CancelAsk => app.pr_watch.ask = None,
        PrWatchMsg::DisarmMerge(key) => {
            app.pr_watch.armed.remove(&key);
        }
        PrWatchMsg::AskTidy(key) => ask_tidy(app, &key),
        PrWatchMsg::DisableTidy(folder) => {
            change_settings(app, |settings| {
                settings.tidy_up.remove(&folder);
            });
        }
        PrWatchMsg::ConfirmTidy => confirm_tidy(app),
        PrWatchMsg::CancelTidy => app.pr_watch.tidy_ask = None,
        PrWatchMsg::TidyFinished {
            key,
            number,
            result,
        } => tidy_finished(app, &key, number, result),
    }
    Task::none()
}

fn tidy_after_update(app: &mut App, key: &str, state: &WatchState) -> Task<Msg> {
    let terminal = state.state != "OPEN" || matches!(state.phase.as_str(), "merged" | "closed");
    if !terminal
        || !app
            .settings
            .tidy_up
            .iter()
            .any(|folder| folder_of(app, key).as_ref() == Some(folder))
    {
        return Task::none();
    }
    let Some(index) = app
        .panes
        .iter()
        .position(|pane| key_of(pane.snapshot.session) == key)
    else {
        return Task::none();
    };
    let Some(pane) = app.panes.get(index) else {
        return Task::none();
    };
    if pane.activity == Some(RuleState::Working)
        || pane.ended()
        || app.pr_watch.tidying.contains(key)
    {
        return Task::none();
    }
    let Some(folder) = pane.launch.as_ref().map(|launch| launch.cwd.clone()) else {
        return Task::none();
    };
    let open_paths = app
        .panes
        .iter()
        .filter(|other| key_of(other.snapshot.session) != key && !other.ended())
        .filter_map(|other| other.launch.as_ref().map(|launch| launch.cwd.clone()))
        .collect::<Vec<_>>();
    let branch = state.head_ref.clone();
    let head_sha = state.head_sha.clone();
    let merged = state.phase == "merged";
    let number = state.number;
    let message_key = key.to_string();
    app.pr_watch.tidying.insert(key.to_string());
    Task::perform(
        async move {
            crate::delivery_load::tidy_pr_worktree(&folder, &open_paths, &branch, &head_sha, merged)
        },
        move |result| {
            Msg::PrWatch(PrWatchMsg::TidyFinished {
                key: message_key,
                number,
                result,
            })
        },
    )
}

fn tidy_finished(app: &mut App, key: &str, number: u64, result: Result<bool, String>) {
    app.pr_watch.tidying.remove(key);
    match result {
        Err(error) => {
            app.status = format!("PR #{number} ended. Session and worktree were kept: {error}")
        }
        Ok(removed_worktree) => {
            let Some(index) = app
                .panes
                .iter()
                .position(|pane| key_of(pane.snapshot.session) == key)
            else {
                return;
            };
            let name = app.panes[index].name.clone();
            let session = app.panes[index].snapshot.session;
            app.send(Message::Kill { session });
            super::panes::remove_pane(app, index);
            app.status = if removed_worktree {
                format!("Closed {name} and removed its worktree after PR #{number} ended.")
            } else {
                format!("Closed {name} after PR #{number} ended.")
            };
        }
    }
}

fn refresh_one(app: &mut App, key: &str) {
    if folder_of(app, key).is_none() {
        app.status = "That session is gone.".to_string();
        return;
    }
    send(app, WatchCommand::Refresh(key.to_string()));
}

fn ask_tidy(app: &mut App, key: &str) {
    let Some(folder) = folder_of(app, key) else {
        app.status = "That session is gone.".to_string();
        return;
    };
    let Some(state) = app.pr_watch.states.get(key) else {
        return;
    };
    if state.provider.as_deref() == Some("azure") {
        return;
    }
    app.pr_watch.tidy_ask = Some(TidyAsk {
        key: key.to_string(),
        folder,
        number: state.number,
        title: state.title.clone(),
    });
}

fn confirm_tidy(app: &mut App) {
    let Some(ask) = app.pr_watch.tidy_ask.take() else {
        return;
    };
    let still_current = folder_of(app, &ask.key).as_deref() == Some(ask.folder.as_str())
        && app.pr_watch.states.get(&ask.key).is_some_and(|state| {
            state.number == ask.number && state.provider.as_deref() != Some("azure")
        });
    if !still_current {
        app.status = "That pull request changed before tidy was enabled.".to_string();
        return;
    }
    change_settings(app, |settings| {
        settings.tidy_up.insert(ask.folder);
    });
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
    let Some(state) = app
        .pr_watch
        .states
        .get(key)
        .filter(|state| pw::can_merge(Some(state)))
    else {
        return;
    };
    let number = state.number;
    if app.settings.merge_confirmed.contains(&folder) {
        arm(app, key, &folder, number);
        return;
    }
    app.pr_watch.ask = Some(pw::merge_ask(key, &folder, state));
}

/// Remembers that the person agreed to merge-when-green for this folder, so it is not asked again, then arms the merge.
fn confirm_merge(app: &mut App) {
    let Some(ask) = app.pr_watch.ask.take() else {
        return;
    };
    let folder = ask.folder.clone();
    change_settings(app, |settings| {
        settings.merge_confirmed.insert(folder);
    });
    arm(app, &ask.key, &ask.folder, ask.number);
}

fn arm(app: &mut App, key: &str, folder: &str, number: u64) {
    app.status = format!("Dawsha will merge PR #{number} once its checks pass.");
    app.pr_watch.armed.insert(
        key.to_string(),
        Armed {
            key: key.to_string(),
            folder: folder.to_string(),
            number,
        },
    );
}
