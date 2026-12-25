//! The reply cards' messages: reading a file's diff, committing and pushing, and running the checks after a reply.
//! Every git and file call runs off the window's thread.

use super::chat::submit_later;
use super::prefs::change_settings;
use super::sidebar;
use super::{position, App, Layout, Msg};
use crate::pane::Kind;
use crate::turn_cards::{diff_rows, suggest_message, summaries, EDIT_SLACK_MS};
use crate::turns_state::{
    Card, CardKey, Checks, Commit, CommitFile, CommitForm, Diff, Picker, Runner,
};
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_core::message::Message;
use dawsha_services::run_commands::{RunCommand, RunOverride};
use dawsha_services::run_discovery::{discover_run_commands, DiscoveryOptions};
use dawsha_services::run_launch::prepare_run_command;
use dawsha_services::run_paths::run_path;
use dawsha_turns::checkpoints::{checkpoint_key, checkpoint_ref};
use dawsha_turns::checks::{
    failure_message, is_failure_message, should_auto_send, CheckRunUpdate, CheckStatus,
    TurnChecksConfig, MAX_CHECKS,
};
use dawsha_turns::runner::{Launch, PlannedCheck, TurnChecksRunner};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(super) mod checks;
mod commit;
mod diff;
mod found;
mod rewind;
mod try_again;

use checks::checks_read;
pub(super) use checks::tick;
pub(super) use checks::{agent_checks, start_agent_checks};
pub use checks::{finished, rerun_key};
use checks::{pick, pick_read, pick_save, pick_toggle, plan_checks, send_failures, stop_watched};
pub use commit::CommitRead;
use commit::{commit_open, commit_ready, commit_run, committed, push_run};
pub use diff::DiffRead;
use diff::{diff_read, read_diff};
pub use found::Offer;
pub(in crate::app) use rewind::restore_mark;
pub use rewind::{Preview, RewindMsg, Row};
pub(super) use try_again::tick as name_tried;
pub use try_again::TryMade;

/// What the person does on a reply card, and what the background work answers.
#[derive(Debug, Clone)]
pub enum TurnMsg {
    /// A tool row is opened to its output, or closed.
    Tool(String),
    File(CardKey, String),
    DiffRead(CardKey, String, Result<DiffRead, String>),
    DiffAll(CardKey, String),
    Review(String),
    /// Opens the pull request form for this folder's branch.
    PullRequest(String),
    OpenFile(String, String),
    OutputMenu(String),
    RetrySession,
    Reveal(String, String),
    Revealed(Result<(), String>),
    CommitOpen(CardKey),
    CommitRead(CardKey, Result<CommitRead, String>),
    CommitMessage(CardKey, String),
    CommitTick(CardKey, String, bool),
    CommitCancel(CardKey),
    CommitRun(CardKey),
    Committed(CardKey, Result<String, String>),
    PushAsk(CardKey),
    PushCancel,
    PushRun,
    Pushed(String, Result<(), String>),
    ChecksPick(String),
    PickRead(String, Result<Vec<(String, String)>, String>),
    PickToggle(String, bool),
    PickAuto(bool),
    PickSave,
    PickCancel,
    FoundRead(String, Result<Vec<crate::check_finder::Found>, String>),
    FoundTick(String, bool),
    FoundUse,
    ChecksRead(CardKey, Result<Vec<PlannedCheck>, String>),
    ChecksStop(SessionId),
    /// The person asks for the checks of this reply once more.
    ChecksAgain(CardKey),
    SendFailures(CardKey),
    ShowOutput(Option<CardKey>),
    Snapshot(Result<(), String>),
    Rewind(RewindMsg),
    Compact(SessionId),
    ClearAsk(SessionId),
    ClearCancel,
    ClearRun(SessionId),
}

const PREPARE_WAIT: Duration = Duration::from_millis(2500);

fn msg(message: TurnMsg) -> Msg {
    Msg::Turn(message)
}

/// The folder a session works in, when it is on this computer.
fn folder_of(app: &App, session: SessionId) -> Option<String> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)?
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .filter(|folder| is_local(Path::new(folder)))
}

/// The agent's own id of a pane's session, which names its checkpoints.
fn agent_id(app: &App, session: SessionId) -> Option<String> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)?
        .agent_session
        .clone()
}

fn now_ms() -> u64 {
    u64::try_from(crate::services::now_millis()).unwrap_or(0)
}

/// Takes the snapshot of the folder before a sent message gets its Enter. A command makes no reply to undo, so it
/// takes none. A slow repository never holds the message for long.
pub(super) fn snapshot_then_submit(
    app: &App,
    session: SessionId,
    kind: Kind,
    text: &str,
) -> Task<Msg> {
    snapshot_then(app, session, text, submit_later(session, kind))
}

/// The same, with the step that presses Enter chosen by the caller.
pub(super) fn snapshot_then(
    app: &App,
    session: SessionId,
    text: &str,
    enter: Task<Msg>,
) -> Task<Msg> {
    let tracked = !text.trim_start().starts_with(['/', '!']);
    let (true, Some(folder), Some(id)) = (tracked, folder_of(app, session), agent_id(app, session))
    else {
        return enter;
    };
    let store = Arc::clone(&app.turns.store);
    let taken = crate::work::perform(
        async move {
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let result = store
                    .lock()
                    .map_err(|_| "The snapshot store is not available.".to_string())
                    .and_then(|mut store| store.prepare_checkpoint(&folder, &id).map(|_| ()));
                let _ = done.send(result);
            });
            wait.recv_timeout(PREPARE_WAIT).unwrap_or(Ok(()))
        },
        |result| msg(TurnMsg::Snapshot(result)),
    );
    taken.chain(enter)
}

/// Takes in a read of the active agent's log: the cards, the snapshot of a new message and the checks of a reply that
/// has just finished.
pub(super) fn read(app: &mut App) -> Task<Msg> {
    let listed = rewind::list(app);
    let Some(stretch) = app.chat.stretches.last() else {
        return listed;
    };
    let (session, part) = (stretch.session, stretch.part);
    let list = summaries(&stretch.turns);
    let asked = stretch
        .turns
        .iter()
        .rev()
        .find(|turn| turn.role == "user" && !turn.id.is_empty())
        .map(|turn| turn.id.clone());
    let working = app.panes.iter().any(|pane| {
        pane.snapshot.session == session
            && pane.activity == Some(dawsha_status::rules::RuleState::Working)
    });
    let seeded = app.turns.watched.session == Some(session);
    if !seeded {
        stop_watched(app);
        app.turns.watched = crate::turns_state::Watched {
            session: Some(session),
            known: list.iter().map(|summary| summary.key.clone()).collect(),
            working,
            asked: asked.map(|id| (id, now_ms())),
        };
        app.turns.streak = 0;
        app.turns.summaries.insert((session, part), list);
        return listed;
    }
    let mut tasks = vec![listed];
    let new_ask = asked.filter(|id| {
        app.turns
            .watched
            .asked
            .as_ref()
            .is_none_or(|(held, _)| held != id)
    });
    if let Some(id) = new_ask {
        let seen_after = app.turns.watched.asked.as_ref().map_or(0, |(_, at)| *at);
        app.turns.watched.asked = Some((id.clone(), now_ms()));
        tasks.push(store_snapshot(app, session, id, seen_after));
    }
    let finished = list
        .last()
        .filter(|summary| {
            !working && app.turns.watched.working && !app.turns.watched.known.contains(&summary.key)
        })
        .cloned();
    if working {
        app.turns.watched.working = true;
    } else {
        app.turns.watched.working = false;
        app.turns.watched.known = list.iter().map(|summary| summary.key.clone()).collect();
    }
    app.turns.summaries.insert((session, part), list);
    if let Some(summary) = finished {
        if !is_failure_message(&summary.request) {
            app.turns.streak = 0;
        }
        tasks.push(plan_checks(app, (session, summary.key)));
    }
    Task::batch(tasks)
}

pub(super) fn store_snapshot(
    app: &App,
    session: SessionId,
    message: String,
    seen_after: u64,
) -> Task<Msg> {
    let (Some(folder), Some(id)) = (folder_of(app, session), agent_id(app, session)) else {
        return Task::none();
    };
    let store = Arc::clone(&app.turns.store);
    crate::work::perform(
        async move {
            store
                .lock()
                .map_err(|_| "The snapshot store is not available.".to_string())?
                .store_checkpoint(&folder, &id, &message, seen_after)
                .map(|_| ())
        },
        |result| msg(TurnMsg::Snapshot(result)),
    )
}

/// The restore points kept for these messages.
pub(super) fn checkpoint_refs(
    folder: &str,
    session: &str,
    ids: &[String],
) -> std::collections::BTreeMap<String, String> {
    dawsha_turns::checkpoint_store::list_checkpoints(folder, session, ids)
}

/// Types a message into an agent and presses Enter; false when the agent cannot take one.
fn say(app: &mut App, session: SessionId, text: &str) -> Option<Task<Msg>> {
    let index = position(app, session)?;
    let pane = &app.panes[index];
    if pane.ended() || pane.activity == Some(dawsha_status::rules::RuleState::Blocked) {
        return None;
    }
    let kind = pane.kind;
    let bytes = crate::chat::composer_bytes(text)?;
    app.send(Message::Input { session, bytes });
    Some(submit_later(session, kind))
}

fn card<'a>(app: &'a mut App, key: &CardKey) -> &'a mut Card {
    app.turns.cards.entry(key.clone()).or_default()
}

/// Selects a file the session wrote in the file manager. A path outside its folder is refused.
fn reveal(folder: String, path: String) -> Task<Msg> {
    crate::work::perform(
        async move {
            let joined = Path::new(&folder).join(&path);
            if !is_local(Path::new(&folder)) || !is_local(&joined) {
                return Err("Network and device paths are not opened.".to_string());
            }
            let root = std::fs::canonicalize(&folder).map_err(|error| error.to_string())?;
            let file = std::fs::canonicalize(&joined)
                .map_err(|_| "The file could not be found.".to_string())?;
            if !file.starts_with(&root) {
                return Err("That file is outside this project.".to_string());
            }
            crate::services::reveal_usage_export(&file)
        },
        |result| msg(TurnMsg::Revealed(result)),
    )
}

pub(super) fn update(app: &mut App, message: TurnMsg) -> Task<Msg> {
    match message {
        TurnMsg::Tool(id) => {
            app.chat
                .view
                .pressed
                .insert(id.clone(), std::time::Instant::now());
            if !app.turns.open_tools.remove(&id) {
                app.turns.open_tools.insert(id);
            }
            return super::chat_view::hold(app);
        }
        TurnMsg::File(key, path) => {
            if card(app, &key).open.remove(&path) {
                return Task::none();
            }
            card(app, &key).open.insert(path.clone());
            return read_diff(app, key, path);
        }
        TurnMsg::DiffRead(key, path, result) => diff_read(app, key, path, result),
        TurnMsg::DiffAll(key, path) => {
            if let Some(Diff::Ready { open, .. }) = card(app, &key).diffs.get_mut(&path) {
                *open = true;
            }
        }
        TurnMsg::Review(folder) => {
            app.files.set_folder(Some(folder));
            app.files.mode = crate::files_ui::FilesMode::SourceControl;
            return super::update(app, Msg::SetLayout(Layout::Files));
        }
        TurnMsg::PullRequest(folder) => {
            if !dawsha_core::local_path::is_local(std::path::Path::new(&folder)) {
                app.status = "Network and device paths are not used.".to_owned();
                return Task::none();
            }
            let shown = super::update(app, Msg::SetLayout(Layout::Delivery));
            let form = super::delivery::open_pr_for(app, folder);
            return Task::batch([shown, form]);
        }
        TurnMsg::OpenFile(folder, path) => {
            app.panel.session.menu = None;
            let file = crate::file_links::FileRef {
                path,
                line: None,
                column: None,
            };
            return super::files::open_file_link(app, folder, file);
        }
        TurnMsg::OutputMenu(path) => {
            let menu = &mut app.panel.session.menu;
            *menu = (menu.as_ref() != Some(&path)).then_some(path);
        }
        TurnMsg::Reveal(folder, path) => {
            app.panel.session.menu = None;
            return reveal(folder, path);
        }
        TurnMsg::RetrySession => return super::session::session_read(app),
        TurnMsg::Revealed(result) => {
            if let Err(error) = result {
                app.status = error;
            }
        }
        TurnMsg::CommitOpen(key) => return commit_open(app, key),
        TurnMsg::CommitRead(key, result) => commit_ready(app, key, result),
        TurnMsg::CommitMessage(key, text) => {
            if let Commit::Editing(form) = &mut card(app, &key).commit {
                form.message = text;
            }
        }
        TurnMsg::CommitTick(key, path, on) => {
            if let Commit::Editing(form) = &mut card(app, &key).commit {
                if let Some(file) = form.files.iter_mut().find(|file| file.path == path) {
                    file.ticked = on;
                }
            }
        }
        TurnMsg::CommitCancel(key) => card(app, &key).commit = Commit::Closed,
        TurnMsg::CommitRun(key) => return commit_run(app, key),
        TurnMsg::Committed(key, result) => committed(app, key, result),
        TurnMsg::PushAsk(key) => app.turns.push = Some(key),
        TurnMsg::PushCancel => app.turns.push = None,
        TurnMsg::PushRun => return push_run(app),
        TurnMsg::Pushed(branch, result) => {
            app.status = match result {
                Ok(()) if branch.is_empty() => "Pushed the branch.".into(),
                Ok(()) => format!("Pushed {branch}."),
                Err(error) => error,
            };
        }
        TurnMsg::ChecksPick(folder) => return pick(app, folder),
        TurnMsg::PickRead(folder, result) => pick_read(app, folder, result),
        TurnMsg::PickToggle(id, on) => pick_toggle(app, id, on),
        TurnMsg::PickAuto(on) => {
            if let Some(picker) = app.turns.picker.as_mut() {
                picker.auto_send = on;
            }
        }
        TurnMsg::PickSave => pick_save(app),
        TurnMsg::PickCancel => app.turns.picker = None,
        TurnMsg::FoundRead(folder, result) => found::read_done(app, folder, result),
        TurnMsg::FoundTick(id, on) => found::tick_one(app, id, on),
        TurnMsg::FoundUse => found::use_them(app),
        TurnMsg::ChecksRead(key, result) => return checks_read(app, key, result),
        TurnMsg::ChecksAgain(key) => return plan_checks(app, key),
        TurnMsg::ChecksStop(session) => {
            if let Some(held) = app.turns.runner.as_ref() {
                held.runner.stop(&session.0.to_string());
            }
            for (key, entry) in &mut app.turns.cards {
                let running = entry.checks.as_ref().is_some_and(|c| !finished(c));
                if key.0 == session && running {
                    entry.checks = None;
                }
            }
        }
        TurnMsg::SendFailures(key) => return send_failures(app, &key),
        TurnMsg::ShowOutput(key) => app.turns.output = key,
        TurnMsg::Rewind(message) => return rewind::update(app, message),
        TurnMsg::Snapshot(result) => {
            // A stored snapshot gives its message the actions.
            app.turns.rewind.listed = None;
            if let Err(error) = result {
                app.status = error;
            }
        }
        TurnMsg::Compact(session) => return command(app, session, "/compact"),
        TurnMsg::ClearAsk(session) => app.turns.clear = Some(session),
        TurnMsg::ClearCancel => app.turns.clear = None,
        TurnMsg::ClearRun(session) => {
            if app.turns.clear.take() == Some(session) {
                return command(app, session, "/clear");
            }
        }
    }
    Task::none()
}

fn command(app: &mut App, session: SessionId, text: &str) -> Task<Msg> {
    say(app, session, text).unwrap_or_else(|| {
        app.status = "The agent cannot take a command right now.".into();
        Task::none()
    })
}
