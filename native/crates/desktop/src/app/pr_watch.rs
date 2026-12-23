//! The pull request watch of the agent sessions in the window: the worker's events, the Fix CI prompt typed into a session on
//! click, and the merge-when-green confirm. Reads and writes run on the worker; this module only sends and applies results.

use std::time::{Duration, Instant};

use iced::Task;

use super::pr_links;
use super::{chat, pr_actions, pr_tidy, prefs::change_settings, App, Msg};
use crate::notify_toast;
use crate::pane::{Kind, Pane, STATUS_TAIL_ROWS};
use crate::pr_watch::{spawn, WatchCommand, WatchEvent, WatchWorker};
use crate::pr_watch_ui::{self as pw, Armed, PrWatchMsg};
use crate::prompt_guard;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_devops::pr::parse_merge_command;
use dawsha_devops::watch::WatchState;
use dawsha_devops::watcher::WatchUpdate;
use dawsha_status::rules::RuleState;

const GH_OVERRIDE: &str = "DAWSHA_GH_COMMAND";
const WORKER_STOPPED: &str = "The pull request watcher has stopped.";
pub(super) const STILL_READING: &str = "Still reading that project. Try again in a moment.";
const LOOK_EVERY: Duration = Duration::from_secs(2);

pub(super) fn key_of(session: SessionId) -> String {
    session.0.to_string()
}

pub(super) fn watched_panes(app: &App) -> impl Iterator<Item = (&Pane, String)> {
    app.panes
        .iter()
        .filter(|pane| pane.kind != Kind::Shell && !pane.ended())
        .filter_map(|pane| {
            let folder = pane.launch.as_ref()?.cwd.clone();
            (!folder.is_empty()).then_some((pane, folder))
        })
}

pub(super) fn folder_of(app: &App, key: &str) -> Option<String> {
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

/// Whether the agent in `pane` is waiting for an approval that an Enter would answer.
pub(super) fn asks_now(pane: &Pane) -> bool {
    let Some(agent) = pane.kind.agent() else {
        return false;
    };
    let start = pane.snapshot.lines.len().saturating_sub(STATUS_TAIL_ROWS);
    pane.activity == Some(RuleState::Blocked)
        || dawsha_status::rules::detect_permission_prompt(
            &pane.snapshot.lines[start..].join("\n"),
            agent,
        )
}

/// [`asks_now`] without the agent's state alone, which a picker that only asks a question also sets.
pub(super) fn asks_approval(pane: &Pane) -> bool {
    let Some(agent) = pane.kind.agent() else {
        return false;
    };
    let start = pane.snapshot.lines.len().saturating_sub(STATUS_TAIL_ROWS);
    dawsha_status::rules::detect_permission_prompt(&pane.snapshot.lines[start..].join("\n"), agent)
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

/// Types `text` into a pane and leaves it unsent; the pane's name, or why it was not typed.
pub(super) fn insert_into_pane(app: &mut App, index: usize, text: &str) -> Result<String, String> {
    let pane = app
        .panes
        .get(index)
        .ok_or_else(|| "That session is not open any more.".to_owned())?;
    if let Some(refusal) = refusal_of(pane) {
        return Err(refusal);
    }
    let (session, name) = (pane.snapshot.session, pane.name.clone());
    if text.trim().is_empty() {
        return Err("There is nothing to add.".to_owned());
    }
    crate::app::when_done::typed(app, session, text.as_bytes());
    app.send(Message::PasteText {
        session,
        text: text.to_owned(),
    });
    Ok(name)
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

pub(super) fn send(app: &mut App, command: WatchCommand) {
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
    if !app.settings.watch_pull_requests {
        // Dropping the worker ends its gh calls; what it last reported is forgotten.
        app.pr_watch.worker = None;
        app.pr_watch.states.clear();
        app.pr_watch.links.clear();
        app.pr_watch.looked_at = None;
        return Task::none();
    }
    ensure_worker(app);
    let sessions: Vec<(String, String)> = watched_panes(app)
        .map(|(pane, folder)| (key_of(pane.snapshot.session), folder))
        .collect();
    let alive: std::collections::BTreeSet<String> =
        sessions.iter().map(|(key, _)| key.clone()).collect();
    pw::forget_missing(&mut app.pr_watch, &alive);
    let targets = sessions
        .iter()
        .filter_map(|(key, folder)| {
            let mut target = pw::target(key, folder);
            match app.pr_watch.links.get(key) {
                Some(link) if link.watched == Some(false) => return None,
                Some(link) if link.watched == Some(true) => target.number = Some(link.number),
                _ => {}
            }
            Some(target)
        })
        .collect();
    if app.pr_watch.worker.is_some() && !pw::sync_targets(&mut app.pr_watch, targets) {
        // Nobody asked for anything: kept quiet, and said when the user acts on a pull request.
        app.pr_watch.worker = None;
        app.pr_watch.failure = Some(WORKER_STOPPED.to_string());
    }
    let events = app
        .pr_watch
        .worker
        .as_ref()
        .map(WatchWorker::drain)
        .unwrap_or_default();
    let mut tasks: Vec<Task<Msg>> = events
        .into_iter()
        .map(|event| apply_event(app, event))
        .collect();
    pr_links::show_link_only(app);
    run_due_merges(app);
    let now = Instant::now();
    let due = !app.pr_watch.exited.is_empty()
        || app
            .pr_watch
            .looked_at
            .is_none_or(|at| now.saturating_duration_since(at) >= LOOK_EVERY);
    if due {
        app.pr_watch.looked_at = Some(now);
        tasks.push(pr_links::scan(app));
        tasks.push(read_projects(
            app,
            sessions.into_iter().map(|(_, folder)| folder),
        ));
        tasks.push(Task::done(Msg::PrWatch(PrWatchMsg::Due)));
    }
    Task::batch(tasks)
}

fn apply_event(app: &mut App, event: WatchEvent) -> Task<Msg> {
    match event {
        WatchEvent::Update(update) => {
            let toast = notice_task(app, &update.key, update.state.as_ref());
            let merged = update.state.as_ref().filter(|state| {
                state.phase == "merged"
                    && app
                        .pr_watch
                        .states
                        .get(&update.key)
                        .is_some_and(|before| before.phase != "merged")
            });
            if let Some(number) = merged.map(|state| state.number) {
                let event = crate::pip_life::PipEvent::Merged {
                    number: Some(number),
                };
                super::pip_life::happened(app, event);
            }
            apply_state(app, *update);
            toast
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

/// Keeps a reported state, remembering a pull request that was seen open.
pub(super) fn apply_state(app: &mut App, update: WatchUpdate) {
    if let Some(state) = update.state.as_ref().filter(|state| state.state == "OPEN") {
        app.pr_watch
            .seen_open
            .insert((update.key.clone(), state.number));
    }
    if let Some(armed) = pw::apply_update(&mut app.pr_watch, update) {
        app.status = pw::disarmed_text(armed.number);
    }
}

/// A pull request whose phase changed: written into the history, and shown as a toast when the window's
/// notifications setting is on.
fn notice_task(app: &mut App, key: &str, state: Option<&WatchState>) -> Task<Msg> {
    let (Some(state), Some(before), Ok(session)) =
        (state, app.pr_watch.states.get(key), key.parse::<u64>())
    else {
        return Task::none();
    };
    let project = folder_of(app, key).unwrap_or_default();
    let attribution = last_segment(&project).to_string();
    let Some(text) = pw::notice_text(Some(&before.phase), state, &attribution) else {
        return Task::none();
    };
    let message = format!("{}. {}", text.title, text.body);
    super::notes_history::add(app, |id| {
        let mut entry = serde_json::json!({
            "id": id,
            "message": message,
            "kind": "info",
            "source": "pr",
            "at": crate::services::now_millis(),
            "read": false,
            "target": {"type": "pane", "paneId": session.to_string()},
        });
        if !attribution.is_empty() {
            entry["group"] = serde_json::json!(attribution);
        }
        entry
    });
    if !app.settings.notify_needs {
        return Task::none();
    }
    crate::work::perform(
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

/// The project a session folder belongs to, as the settings key it. None while it is still being read.
pub(super) fn project_key(app: &App, folder: &str) -> Option<String> {
    app.pr_watch.projects.get(folder).cloned()
}

pub(super) fn merge_command_of(app: &App, folder: &str) -> String {
    project_key(app, folder)
        .and_then(|project| app.settings.merge_commands.get(&project).cloned())
        .unwrap_or_else(|| pw::MERGE_COMMAND.to_string())
}

/// Reads the main checkout of each watched folder that is not known yet.
fn read_projects(app: &mut App, folders: impl Iterator<Item = String>) -> Task<Msg> {
    let new: Vec<String> = folders
        .filter(|folder| {
            !app.pr_watch.projects.contains_key(folder) && !app.pr_watch.reading.contains(folder)
        })
        .collect();
    let tasks = new.into_iter().map(|folder| {
        app.pr_watch.reading.insert(folder.clone());
        let asked = folder.clone();
        crate::work::perform(
            async move { crate::pr_tidy::project_of(&asked) },
            move |project| {
                Msg::PrWatch(PrWatchMsg::Rooted {
                    folder: folder.clone(),
                    project,
                })
            },
        )
    });
    Task::batch(tasks.collect::<Vec<_>>())
}

fn run_due_merges(app: &mut App) {
    let due: Vec<(Armed, WatchCommand)> = app
        .pr_watch
        .armed
        .values()
        .filter_map(|armed| {
            let tried = app.pr_watch.tried.get(&armed.key).map(String::as_str);
            let state = app.pr_watch.states.get(&armed.key)?;
            let template = merge_command_of(app, &armed.folder);
            let admin = parse_merge_command(&template, state.number, &state.head_sha)
                .is_ok_and(|(_, admin)| admin);
            let ready = pw::with_admin(state, admin);
            match pw::merge_command(armed, Some(&ready), tried)? {
                WatchCommand::Merge {
                    key,
                    folder,
                    number,
                    head_sha,
                    ..
                } => Some((
                    armed.clone(),
                    WatchCommand::Merge {
                        key,
                        folder,
                        number,
                        head_sha,
                        command: template,
                    },
                )),
                _ => None,
            }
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

/// Sends the failed checks of each session that asked for it, once per failing commit, while its agent is idle.
fn auto_fix(app: &mut App) {
    let due: Vec<(String, String)> = app
        .pr_watch
        .fix_auto
        .iter()
        .filter_map(|(key, last)| {
            let state = app.pr_watch.states.get(key)?;
            let idle = app.panes.iter().any(|pane| {
                key_of(pane.snapshot.session) == *key
                    && !pane.ended()
                    && !matches!(pane.activity, Some(RuleState::Working | RuleState::Blocked))
            });
            let failing = state.phase == "failed"
                && state.pending == 0
                && state.failed_count > 0
                && !state.head_sha.is_empty()
                && state.head_sha != *last;
            (idle && failing).then(|| (key.clone(), state.head_sha.clone()))
        })
        .collect();
    for (key, head) in due {
        app.pr_watch.fix_auto.insert(key.clone(), head);
        pr_actions::fix(app, &key);
    }
}

/// Handles one message from the pull request menu or its dialogs.
pub(super) fn pr_watch_update(app: &mut App, message: PrWatchMsg) -> Task<Msg> {
    if !matches!(
        message,
        PrWatchMsg::ToggleMenu(_)
            | PrWatchMsg::Rooted { .. }
            | PrWatchMsg::Linked { .. }
            | PrWatchMsg::Due
            | PrWatchMsg::TidyChecked { .. }
            | PrWatchMsg::TidyRemoved { .. }
    ) {
        app.pr_watch.menu = None;
    }
    // These are also items of the pane's "…" menu, which closes when one is chosen.
    if matches!(
        message,
        PrWatchMsg::ToggleMenu(_)
            | PrWatchMsg::Fix(_)
            | PrWatchMsg::AskMerge(_)
            | PrWatchMsg::DisarmMerge(_)
    ) {
        app.sidebar.menu = None;
    }
    match message {
        PrWatchMsg::ToggleMenu(key) => {
            app.pr_watch.menu = (app.pr_watch.menu.as_deref() != Some(key.as_str())).then_some(key);
        }
        PrWatchMsg::CloseMenu => {}
        PrWatchMsg::OpenInBrowser(key) => pr_actions::open_in_browser(app, &key),
        PrWatchMsg::Fix(key) => pr_actions::fix(app, &key),
        PrWatchMsg::ToggleFixAuto(key) => pr_actions::toggle_fix_auto(app, &key),
        PrWatchMsg::AskMerge(key) => pr_actions::ask_merge(app, &key),
        PrWatchMsg::ConfirmMerge => pr_actions::confirm_merge(app),
        PrWatchMsg::CancelAsk => app.pr_watch.ask = None,
        PrWatchMsg::DisarmMerge(key) => {
            app.pr_watch.armed.remove(&key);
        }
        PrWatchMsg::EditCommand(key) => pr_actions::edit_command(app, &key),
        PrWatchMsg::CommandText(text) => {
            if let Some(edit) = app.pr_watch.command_edit.as_mut() {
                edit.text = text;
                edit.error = None;
            }
        }
        PrWatchMsg::SaveCommand => pr_actions::save_command(app),
        PrWatchMsg::CancelCommand => app.pr_watch.command_edit = None,
        PrWatchMsg::AskTidy(key) => pr_actions::ask_tidy(app, &key),
        PrWatchMsg::DisableTidy(project) => {
            change_settings(app, |settings| {
                settings
                    .tidy_up
                    .retain(|item| !crate::recent::same(item, &project));
            });
        }
        PrWatchMsg::ConfirmTidy => pr_actions::confirm_tidy(app),
        PrWatchMsg::CancelTidy => app.pr_watch.tidy_ask = None,
        PrWatchMsg::Rooted { folder, project } => {
            app.pr_watch.reading.remove(&folder);
            let key = project.or_else(|| crate::recent::clean(&folder));
            if let Some(key) = key {
                app.pr_watch.projects.insert(folder, key);
            }
        }
        PrWatchMsg::Linked { key, url, origin } => {
            pr_links::answered(app, &key, &url, origin.as_deref());
        }
        PrWatchMsg::Due => {
            auto_fix(app);
            return pr_tidy::due(app);
        }
        PrWatchMsg::TidyChecked {
            key,
            number,
            result,
        } => pr_tidy::checked(app, &key, number, result),
        PrWatchMsg::TidyRemoved {
            name,
            number,
            merged,
            result,
        } => pr_tidy::removed(app, &name, number, merged, result),
    }
    Task::none()
}
