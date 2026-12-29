//! `dawsha agent start` and `close`: the folder check, the limits, the question, the new pane beside the caller's, and
//! closing only what the caller opened.

use super::agent::{ask_or_run, not_found, push};
use super::agent_panes::{label_of, opener, pane, project_of, read_state, screen_of};
use super::agent_state::{Job, Stage, Then};
use super::{agent_send, AgentMsg, App, Msg};
use crate::agent_control::agent_name;
use crate::agent_control::approvals::{Ask, AskKind};
use crate::agent_control::flows::{ready_step, Reading};
use crate::agent_control::folder::check_start_folder;
use crate::agent_control::reply::{err, ok};
use crate::agent_control::rules::{open_limit, project_for_folder};
use crate::settings::AgentOpened;
use crate::worktree_setup::Account;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use serde_json::json;
use std::time::{Duration, Instant};

const READY_WAIT: Duration = Duration::from_secs(30);

/// The pane an agent asked for.
#[derive(Debug, Clone)]
pub(super) struct OpenSpec {
    pub agent: String,
    pub folder: String,
    pub name: Option<String>,
    pub prompt: Option<String>,
    pub focus: bool,
}

/// What the person is told after an agent opened a pane.
#[derive(Debug, Clone)]
pub struct Opened {
    pub pane: SessionId,
    pub message: String,
}

/// Checks the folder off the window's thread; the command goes on in [`folder_checked`].
pub(super) fn check_folder(
    app: &mut App,
    mut job: Job,
    spec: OpenSpec,
    requested: Option<String>,
    from_cwd: &str,
) -> Task<Msg> {
    let id = job.id;
    let caller_cwd = job.caller.cwd.clone();
    let from = from_cwd.to_string();
    let projects = app.settings.recent_folders.clone();
    job.stage = Stage::Folder(spec);
    app.control.jobs.push(job);
    crate::work::perform(
        async move { check_start_folder(requested.as_deref(), &from, &caller_cwd, &projects) },
        move |result| Msg::Agent(AgentMsg::Folder(id, result)),
    )
}

/// The folder check finished.
pub(super) fn folder_checked(app: &mut App, id: u64, result: Result<String, String>) -> Task<Msg> {
    let Some(at) = app.control.jobs.iter().position(|job| job.id == id) else {
        return Task::none();
    };
    let mut job = app.control.jobs.remove(at);
    let Stage::Folder(mut spec) = std::mem::replace(&mut job.stage, Stage::Idle) else {
        app.control.jobs.push(job);
        return Task::none();
    };
    let caller = job.caller.session;
    let name = label_of(app, caller);
    match result {
        Ok(folder) => spec.folder = folder,
        Err(message) => {
            job.finish(&err("invalid_cwd", message.clone()));
            return super::agent_notes::note(app, format!("{name}: start was refused: {message}"));
        }
    }
    let held = project_for_folder(&app.settings.recent_folders, &spec.folder).is_some();
    if !held && project_of(app, caller).is_none() {
        job.finish(&err("invalid_cwd", "No Dawsha project holds that folder."));
        return Task::none();
    }
    if let Some(limit) = limit(app, caller) {
        job.finish(&err(limit.code, limit.message));
        return Task::none();
    }
    let ask = Ask {
        kind: AskKind::Open,
        caller: caller.0.to_string(),
        caller_label: name,
        target: None,
        target_label: format!("a new {} pane", agent_name(&spec.agent)),
        target_agent: spec.agent.clone(),
        folder: Some(spec.folder.clone()),
        text: spec.prompt.clone(),
    };
    let wanted = app.settings.agent_status.ask_open;
    ask_or_run(app, job, ask, wanted, Then::Open(spec))
}

/// The 8 panes and 2 levels, counting what is already on its way.
fn limit(app: &App, caller: SessionId) -> Option<crate::agent_control::args::Refused> {
    let mut panes: Vec<(String, Option<String>)> = app
        .panes
        .iter()
        .filter(|p| !p.ended())
        .map(|p| {
            let by = opener(app, p.snapshot.session).map(|(by, ..)| by);
            (p.snapshot.session.0.to_string(), by)
        })
        .collect();
    let coming = app
        .control
        .jobs
        .iter()
        .filter(|j| matches!(j.stage, Stage::Spawned { .. }));
    panes.extend(coming.map(|j| {
        (
            format!("new-{}", j.id),
            Some(j.caller.session.0.to_string()),
        )
    }));
    open_limit(&panes, &caller.0.to_string())
}

/// Sends the start to the supervisor; the pane is matched when it appears.
pub(super) fn open(app: &mut App, job: Job, spec: OpenSpec) -> Task<Msg> {
    if let Some(limit) = limit(app, job.caller.session) {
        job.finish(&err(limit.code, limit.message));
        return Task::none();
    }
    let index = match spec.agent.as_str() {
        "claude" => 1,
        "codex" => 2,
        _ => 3,
    };
    let account = Account::Same(super::own_account::of(app, job.caller.session));
    let folder = spec.folder.clone();
    let Some(command) =
        super::launch::spawn_capped(app, index, Vec::new(), folder, None, false, account)
    else {
        job.finish(&err(
            "dawsha_unavailable",
            "Dawsha cannot start that agent.",
        ));
        return Task::none();
    };
    let deadline = Instant::now() + READY_WAIT;
    push(
        app,
        job,
        Stage::Spawned {
            spec,
            command,
            deadline,
        },
    )
}

/// A pane appeared: if an agent asked for it, it is named, placed beside the caller's and marked as theirs.
pub(super) fn pane_appeared(app: &mut App, session: SessionId, focused: Option<SessionId>) {
    let Some(command) = app.commands.get(&session) else {
        return;
    };
    let Some(launch) = pane(app, session).and_then(|p| p.launch.clone()) else {
        return;
    };
    let waiting = app.control.jobs.iter().position(|job| {
        matches!(&job.stage, Stage::Spawned { spec, command: sent, .. } if sent == command && spec.folder == launch.cwd)
    });
    let Some(at) = waiting else { return };
    let mut job = app.control.jobs.remove(at);
    let Stage::Spawned { spec, deadline, .. } = std::mem::replace(&mut job.stage, Stage::Idle)
    else {
        return;
    };
    let caller = job.caller.session;
    let opened = AgentOpened {
        by: caller.0.to_string(),
        agent: job.caller.agent.to_string(),
        name: label_of(app, caller),
    };
    let key = super::files::scm::baseline_key(session, launch.started_at);
    super::prefs::change_settings(app, |settings| {
        settings.agent_opened.insert(key, opened.clone());
    });
    let short = match spec.agent.as_str() {
        "claude" => "Claude",
        other => agent_name(other),
    };
    let title = spec
        .name
        .as_deref()
        .and_then(crate::care::clean_name)
        .or_else(|| crate::care::clean_name(&format!("{short} for {}", opened.name)))
        .unwrap_or_else(|| short.to_string());
    super::care::change(app, session.0, |mine| mine.name = Some(title.clone()));
    app.control.notice = Some(Opened {
        pane: session,
        message: format!(
            "{} opened a {} pane: {title}, in {}",
            opened.name,
            agent_name(&spec.agent),
            crate::recent::label(&spec.folder)
        ),
    });
    place_beside(app, session, caller, spec.focus, focused);
    job.stage = Stage::Readying {
        spec,
        target: session,
        deadline,
    };
    app.control.jobs.push(job);
}

/// Puts the new pane right after the caller's; without focus, the person's pane stays focused.
fn place_beside(
    app: &mut App,
    session: SessionId,
    caller: SessionId,
    focus: bool,
    focused: Option<SessionId>,
) {
    let Some(at) = app.panes.iter().position(|p| p.snapshot.session == session) else {
        return;
    };
    let pane = app.panes.remove(at);
    let beside = app.panes.iter().position(|p| p.snapshot.session == caller);
    app.panes
        .insert(beside.map_or(app.panes.len(), |i| i + 1), pane);
    let keep = if focus { Some(session) } else { focused };
    if let Some(index) = keep.and_then(|id| app.panes.iter().position(|p| p.snapshot.session == id))
    {
        app.focused = index;
    }
}

/// Waits for the agent's input box, then types the first prompt if there is one.
pub(super) fn ready(
    app: &mut App,
    job: Job,
    spec: OpenSpec,
    target: SessionId,
    deadline: Instant,
    now: Instant,
) -> Task<Msg> {
    let reading = Reading {
        state: read_state(app, target),
        tail: screen_of(app, target, 30),
        running: pane(app, target).is_some_and(|p| !p.ended()),
    };
    let id = target.0.to_string();
    let Some(envelope) = ready_step(&id, &reading, spec.prompt.is_some(), deadline, now) else {
        return push(
            app,
            job,
            Stage::Readying {
                spec,
                target,
                deadline,
            },
        );
    };
    if envelope.get("error").is_some() {
        job.finish(&envelope);
        return Task::none();
    }
    let result =
        json!({ "id": id, "agent": spec.agent, "cwd": spec.folder, "state": reading.state.word() });
    match spec.prompt {
        None => {
            job.finish(&ok(result));
            Task::none()
        }
        // The prompt is typed, never put on the command line, where cmd.exe would read it as commands.
        Some(text) => agent_send::send(
            app,
            job,
            agent_send::SendSpec {
                target,
                text: agent_send::Text {
                    text,
                    wait: false,
                    timeout_ms: None,
                },
                opened: Some(result),
            },
        ),
    }
}

/// Closes a pane the caller opened itself; any other is refused.
pub(super) fn close(app: &mut App, job: Job, id: &str) -> Task<Msg> {
    let Some(at) = app
        .panes
        .iter()
        .position(|p| p.snapshot.session.0.to_string() == id)
    else {
        job.finish(&not_found(id));
        return Task::none();
    };
    let session = app.panes[at].snapshot.session;
    let caller = job.caller.session;
    if opener(app, session).is_none_or(|(by, ..)| by != caller.0.to_string()) {
        job.finish(&err(
            "not_opened_by_you",
            "You can only close panes you opened yourself with dawsha agent start.",
        ));
        return Task::none();
    }
    let note = format!(
        "{} closed the pane it opened: {}",
        label_of(app, caller),
        app.panes[at].name
    );
    app.send(Message::Kill { session });
    super::panes::remove_pane(app, at);
    job.finish(&ok(json!({ "id": id })));
    super::agent_notes::note(app, note)
}
