//! The "New chat" dialog: the model that answers first.

use super::start_flow::{check_agents, launch, show_sessions, Launch, StartMsg};
use super::{App, Msg, LAUNCHERS};
use crate::model_list::{kind_of, prepare_local, Choice, Picker};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_models::{start_args, Maker, Model};
use dawsha_workspace::{probe_repo, RepoProbe};
use iced::widget::text_editor;
use iced::Task;
use std::path::Path;
use std::time::SystemTime;

pub const PROMPT_MAX: usize = 8000;

/// The open dialog.
pub struct ChatDialog {
    pub project: String,
    pub model: Model,
    pub search: Picker,
    pub prompt: text_editor::Content,
    pub worktree: bool,
    pub full_access: bool,
    /// The saved account a Claude chat gets of its own; None for the main one.
    pub account: Option<String>,
    pub probe: Option<RepoProbe>,
    pub busy: bool,
    /// The local model is loaded.
    pub loaded: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ChatMsg {
    Open,
    Cancel,
    Project(String),
    Model(Model),
    Search(String),
    Prompt(text_editor::Action),
    Worktree(bool),
    FullAccess(bool),
    Account(Option<String>),
    Probed(String, RepoProbe),
    Start,
    /// The local model was loaded, or why not.
    Loaded(Result<u32, String>),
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
    let Some(project) = app.start.chat.as_ref().map(|d| d.project.clone()) else {
        return Task::none();
    };
    let Some(folder) = folder_of(app, &project) else {
        if let Some(dialog) = app.start.chat.as_mut() {
            dialog.probe = Some(RepoProbe::default());
        }
        return Task::none();
    };
    crate::work::perform(async move { probe_repo(&folder) }, move |found| {
        Msg::StartUi(StartMsg::Chat(ChatMsg::Probed(project.clone(), found)))
    })
}

fn open(app: &mut App) -> Task<Msg> {
    app.show_new = false;
    app.start.new = None;
    let listed = super::sidebar::projects(app);
    let Some(first) = listed.first() else {
        app.status = "Add a project first, then start a chat.".into();
        return Task::none();
    };
    let focused = super::sidebar::sessions(app)
        .into_iter()
        .find(|session| session.pane == app.focused)
        .map(|session| session.project)
        .filter(|id| listed.iter().any(|p| &p.id == id));
    let project = focused.unwrap_or_else(|| first.id.clone());
    let model = first_model(app, &project);
    app.start.chat = Some(ChatDialog {
        project,
        model,
        search: Picker::default(),
        prompt: text_editor::Content::new(),
        worktree: false,
        full_access: false,
        account: None,
        probe: None,
        busy: false,
        loaded: false,
        error: None,
    });
    Task::batch([
        probe(app),
        check_agents(app),
        super::chat_box::read_models(app),
    ])
}

/// The model the project's chat used last, else the first one that can be started.
fn first_model(app: &mut App, project: &str) -> Model {
    let folder = folder_of(app, project).unwrap_or_default();
    let last = super::chat_memory::last_model(app, &folder);
    // Until the list is read nothing says the last one is gone.
    if let Some(last) = last.clone().filter(|_| app.models.catalog.is_none()) {
        return last;
    }
    let listed = app.models.now().models;
    let found = last.and_then(|last| {
        listed
            .iter()
            .find(|m| m.maker == last.maker && m.id == last.id)
            .cloned()
    });
    found
        .or_else(|| {
            listed
                .iter()
                .find(|m| installed(app, kind_of(m.maker)))
                .cloned()
        })
        .unwrap_or_else(|| crate::model_list::as_set(Maker::Claude))
}

/// A pane the dialog asked for is there: its chat knows the model it was started with.
pub(super) fn appeared(app: &mut App, session: SessionId) {
    let Some(at) = super::position(app, session) else {
        return;
    };
    let kind = app.panes[at].kind;
    let Some(cwd) = app.panes[at].launch.as_ref().map(|l| l.cwd.clone()) else {
        return;
    };
    let waiting = app
        .start
        .made
        .iter()
        .position(|(folder, choice)| *folder == cwd && kind_of(choice.model.maker) == kind);
    let Some(waiting) = waiting else {
        return;
    };
    let (_, choice) = app.start.made.remove(waiting);
    app.panes[at].local = choice.model.maker == Maker::Local;
    super::chat_memory::remember_in(app, &cwd, &choice.model);
    // Claude not told on the command line keeps its own setting.
    if kind != Kind::Claude || !start_args(&choice.model, None, None).is_empty() {
        let chat = app.chat.ensure(session);
        chat.start(session, kind);
        chat.running.insert(session, choice);
    }
}

fn dialog_loaded(app: &App) -> bool {
    app.start.chat.as_ref().is_some_and(|dialog| dialog.loaded)
}

fn start(app: &mut App) -> Task<Msg> {
    let Some(dialog) = app.start.chat.as_ref() else {
        return Task::none();
    };
    if dialog.busy || dialog.probe.is_none() {
        return Task::none();
    }
    let text = dialog.prompt.text().trim().to_string();
    let model = dialog.model.clone();
    let (project, kind) = (dialog.project.clone(), kind_of(model.maker));
    let (worktree, full_access) = (dialog.worktree, dialog.full_access);
    let account = super::own_account::picked(dialog.account.clone());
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
    if let Some(dialog) = app.start.chat.as_mut() {
        dialog.error.clone_from(&refused);
        dialog.busy = refused.is_none() && worktree;
    }
    let (Some(folder), Some(index), None) = (folder, index, refused) else {
        return Task::none();
    };
    let unloaded = model.maker == Maker::Local && !dialog_loaded(app);
    if unloaded {
        if let Some(dialog) = app.start.chat.as_mut() {
            dialog.busy = true;
        }
        return crate::work::perform(async move { prepare_local(&model) }, |result| {
            Msg::StartUi(StartMsg::Chat(ChatMsg::Loaded(result)))
        });
    }
    let what = Launch {
        index,
        folder: folder.clone(),
        kind,
        chat: Some(true),
        full_access,
        account,
        prompt: Some(text),
        model: Some(Choice {
            model,
            effort: None,
        }),
    };
    if !worktree {
        app.start.chat = None;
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

pub(super) fn update(app: &mut App, message: ChatMsg) -> Task<Msg> {
    // What is being started stays what was asked for.
    let busy = app.start.chat.as_ref().is_some_and(|dialog| dialog.busy);
    let asks = matches!(
        message,
        ChatMsg::Project(_)
            | ChatMsg::Model(_)
            | ChatMsg::Worktree(_)
            | ChatMsg::FullAccess(_)
            | ChatMsg::Account(_)
    );
    if busy && asks {
        return Task::none();
    }
    match message {
        ChatMsg::Open => return open(app),
        ChatMsg::Cancel => {
            if app.start.chat.as_ref().is_some_and(|d| !d.busy) {
                app.start.chat = None;
            }
        }
        ChatMsg::Project(id) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                dialog.project = id;
                dialog.probe = None;
                dialog.worktree = false;
            }
            return probe(app);
        }
        ChatMsg::Model(model) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                if dialog.model.maker != model.maker {
                    dialog.full_access = false;
                }
                dialog.model = model;
                dialog.loaded = false;
            }
        }
        ChatMsg::Search(query) => {
            // The chat starts on the model that is lit, so a search that hides it lights the first one found.
            let listed = crate::model_list::shown(&app.models.now(), &query);
            let Some(dialog) = app.start.chat.as_mut() else {
                return Task::none();
            };
            dialog.search.query = query;
            let same = |m: &Model| m.maker == dialog.model.maker && m.id == dialog.model.id;
            if !dialog.busy && !listed.iter().any(same) {
                if let Some(first) = listed.into_iter().next() {
                    return update(app, ChatMsg::Model(first));
                }
            }
        }
        ChatMsg::Prompt(action) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                dialog.prompt.perform(action);
                dialog.error = None;
            }
        }
        ChatMsg::Worktree(on) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                dialog.worktree = on;
            }
        }
        ChatMsg::FullAccess(on) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                dialog.full_access = on;
            }
        }
        ChatMsg::Account(account) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                dialog.account = account;
            }
        }
        ChatMsg::Probed(project, found) => {
            if let Some(dialog) = app.start.chat.as_mut() {
                if dialog.project == project {
                    dialog.probe = Some(found);
                }
            }
        }
        ChatMsg::Start => return start(app),
        ChatMsg::Loaded(result) => {
            let Some(dialog) = app.start.chat.as_mut() else {
                return Task::none();
            };
            dialog.busy = false;
            match result {
                Ok(window) => {
                    if let Some(local) = dialog.model.local.as_mut() {
                        local.loaded = Some(window);
                    }
                    dialog.loaded = true;
                    return start(app);
                }
                Err(why) => dialog.error = Some(why),
            }
        }
    }
    Task::none()
}
