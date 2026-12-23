//! The "New relay chat" dialog: the first agent of a chat that others can take over.

use super::start_flow::{check_agents, launch, show_sessions, Launch, StartMsg};
use super::start_new::AGENTS;
use super::{App, Msg, LAUNCHERS};
use crate::pane::Kind;
use dawsha_core::local_path::is_local;
use dawsha_workspace::{probe_repo, RepoProbe};
use iced::widget::text_editor;
use iced::Task;
use std::path::Path;
use std::time::SystemTime;

pub const PROMPT_MAX: usize = 8000;

/// The open dialog.
pub struct RelayDialog {
    pub project: String,
    pub agent: Kind,
    pub prompt: text_editor::Content,
    pub worktree: bool,
    pub full_access: bool,
    pub probe: Option<RepoProbe>,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum RelayMsg {
    Open,
    Cancel,
    Project(String),
    Agent(Kind),
    Prompt(text_editor::Action),
    Worktree(bool),
    FullAccess(bool),
    Probed(String, RepoProbe),
    Start,
}

/// Whether an agent can be started: every one the version check does not report missing.
pub fn installed(app: &App, kind: Kind) -> bool {
    app.agent_versions
        .rows
        .iter()
        .find(|row| row.name == version_name(kind))
        .is_none_or(|row| row.installed.is_some())
}

/// The name the version check gives an agent.
pub fn version_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Codex => "Codex CLI",
        Kind::Antigravity => "Antigravity CLI",
        _ => "Claude Code",
    }
}

fn folder_of(app: &App, project: &str) -> Option<String> {
    super::sidebar::projects(app)
        .into_iter()
        .find(|p| p.id == project)
        .map(|p| p.folder)
        .filter(|folder| !folder.is_empty() && is_local(Path::new(folder)))
}

fn probe(app: &mut App) -> Task<Msg> {
    let Some(project) = app.start.relay.as_ref().map(|d| d.project.clone()) else {
        return Task::none();
    };
    let Some(folder) = folder_of(app, &project) else {
        if let Some(dialog) = app.start.relay.as_mut() {
            dialog.probe = Some(RepoProbe::default());
        }
        return Task::none();
    };
    crate::work::perform(async move { probe_repo(&folder) }, move |found| {
        Msg::StartUi(StartMsg::Relay(RelayMsg::Probed(project.clone(), found)))
    })
}

fn open(app: &mut App) -> Task<Msg> {
    app.show_new = false;
    app.start.new = None;
    let listed = super::sidebar::projects(app);
    let Some(first) = listed.first() else {
        app.status = "Add a project first, then start a relay chat.".into();
        return Task::none();
    };
    let focused = super::sidebar::sessions(app)
        .into_iter()
        .find(|session| session.pane == app.focused)
        .map(|session| session.project)
        .filter(|id| listed.iter().any(|p| &p.id == id));
    let agent = AGENTS
        .into_iter()
        .find(|kind| installed(app, *kind))
        .unwrap_or(Kind::Claude);
    app.start.relay = Some(RelayDialog {
        project: focused.unwrap_or_else(|| first.id.clone()),
        agent,
        prompt: text_editor::Content::new(),
        worktree: false,
        full_access: false,
        probe: None,
        busy: false,
        error: None,
    });
    Task::batch([probe(app), check_agents(app)])
}

fn start(app: &mut App) -> Task<Msg> {
    let Some(dialog) = app.start.relay.as_ref() else {
        return Task::none();
    };
    if dialog.busy || dialog.probe.is_none() {
        return Task::none();
    }
    let text = dialog.prompt.text().trim().to_string();
    let (project, kind) = (dialog.project.clone(), dialog.agent);
    let (worktree, full_access) = (dialog.worktree, dialog.full_access);
    let folder =
        folder_of(app, &project).and_then(|folder| super::resume::checked_folder(&folder).ok());
    let refused = if text.is_empty() {
        Some("Enter the first message of the chat.".to_string())
    } else if text.chars().count() > PROMPT_MAX {
        Some(format!(
            "The message is longer than {PROMPT_MAX} characters."
        ))
    } else if folder.is_none() {
        Some("The project folder is not usable.".to_string())
    } else if !installed(app, kind) {
        Some(format!(
            "{} is not installed. Choose another agent.",
            kind.label()
        ))
    } else if app.link.is_none() {
        Some("Not connected to the session supervisor.".to_string())
    } else {
        None
    };
    let index = LAUNCHERS.iter().position(|(known, ..)| *known == kind);
    if let Some(dialog) = app.start.relay.as_mut() {
        dialog.error.clone_from(&refused);
        dialog.busy = refused.is_none() && worktree;
    }
    let (Some(folder), Some(index), None) = (folder, index, refused) else {
        return Task::none();
    };
    let what = Launch {
        index,
        folder: folder.clone(),
        kind,
        chat: Some(true),
        full_access,
        prompt: Some(text),
    };
    if !worktree {
        app.start.relay = None;
        let shown = show_sessions(app);
        launch(app, what, folder, false);
        return shown;
    }
    let short = crate::worktree_launch::short_id(SystemTime::now());
    crate::work::perform(
        async move { crate::worktree_launch::create_worktree(&folder, &short, None) },
        move |result| Msg::StartUi(StartMsg::Made(what.clone(), result)),
    )
}

pub(super) fn update(app: &mut App, message: RelayMsg) -> Task<Msg> {
    match message {
        RelayMsg::Open => return open(app),
        RelayMsg::Cancel => {
            if app.start.relay.as_ref().is_some_and(|d| !d.busy) {
                app.start.relay = None;
            }
        }
        RelayMsg::Project(id) => {
            if let Some(dialog) = app.start.relay.as_mut() {
                dialog.project = id;
                dialog.probe = None;
                dialog.worktree = false;
            }
            return probe(app);
        }
        RelayMsg::Agent(kind) => {
            if let Some(dialog) = app.start.relay.as_mut() {
                dialog.agent = kind;
                dialog.full_access = false;
            }
        }
        RelayMsg::Prompt(action) => {
            if let Some(dialog) = app.start.relay.as_mut() {
                dialog.prompt.perform(action);
                dialog.error = None;
            }
        }
        RelayMsg::Worktree(on) => {
            if let Some(dialog) = app.start.relay.as_mut() {
                dialog.worktree = on;
            }
        }
        RelayMsg::FullAccess(on) => {
            if let Some(dialog) = app.start.relay.as_mut() {
                dialog.full_access = on;
            }
        }
        RelayMsg::Probed(project, found) => {
            if let Some(dialog) = app.start.relay.as_mut() {
                if dialog.project == project {
                    dialog.probe = Some(found);
                }
            }
        }
        RelayMsg::Start => return start(app),
    }
    Task::none()
}
