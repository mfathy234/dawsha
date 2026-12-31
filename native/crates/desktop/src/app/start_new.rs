//! The New session dialog: a project, an agent, how it opens and whether it gets its own worktree.

use super::start_flow::{check_agents, launch, show_sessions, Launch, StartMsg};
use super::{change_settings, App, Msg, LAUNCHERS};
use crate::frame::project::Project;
use crate::pane::Kind;
use dawsha_core::local_path::is_local;
use dawsha_models::Model;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::text_editor;
use iced::widget::Id;
use iced::Task;
use std::path::Path;
use std::time::{Instant, SystemTime};

pub const SEARCH_ID: &str = "start-filter";
pub const RACE_TASK_ID: &str = "start-race-task";
pub const AGENTS: [Kind; 3] = [Kind::Claude, Kind::Codex, Kind::Antigravity];

/// The open dialog.
#[derive(Debug)]
pub struct NewDialog {
    pub query: String,
    pub selected: usize,
    /// The agent picked for a project, by project id.
    pub agents: Vec<(String, Kind)>,
    /// Terminal or Chat picked for the current agent; None follows the settings.
    pub chat: Option<bool>,
    pub worktree: bool,
    /// The saved account a Claude session gets of its own; None for the main one.
    pub account: Option<String>,
    /// The local files a new worktree of a project would not get, by project id.
    pub suggestion: Option<(String, Vec<String>)>,
    pub problem: Option<String>,
    /// Whether the selected project's shared-task form is shown.
    pub race_form: bool,
    /// Shared task text, kept only while this dialog is open.
    pub race_task: text_editor::Content,
    /// The requested agent and optional model for each copy.
    pub race_agents: Vec<RaceAgentDraft>,
    /// Whether worktree creation is running.
    pub race_busy: bool,
    /// Error shown when no copy could be made.
    pub race_error: Option<String>,
    /// Git check for the selected project, keyed by project id.
    pub race_repo: Option<(String, bool)>,
}

impl Default for NewDialog {
    fn default() -> Self {
        Self {
            query: String::new(),
            selected: 0,
            agents: Vec::new(),
            chat: None,
            worktree: false,
            account: None,
            suggestion: None,
            problem: None,
            race_form: false,
            race_task: text_editor::Content::new(),
            race_agents: Vec::new(),
            race_busy: false,
            race_error: None,
            race_repo: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RaceAgentDraft {
    pub kind: Kind,
    pub model: Option<Model>,
}

impl Default for RaceAgentDraft {
    fn default() -> Self {
        Self {
            kind: Kind::Claude,
            model: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum NewMsg {
    Open,
    Close,
    Query(String),
    Hover(usize),
    Agent(Kind),
    Chat(bool),
    Worktree(bool),
    Account(Option<String>),
    /// Starts in the project at this place of the filtered list.
    Start(usize),
    Resume,
    SavePreset,
    SetupOpen,
    AddProject,
    Inspected(String, Vec<String>),
    SaveSuggestion,
    DismissSuggestion,
    RaceForm(bool),
    RaceTask(text_editor::Action),
    RaceAdd,
    RaceRemove(usize),
    RaceAgent(usize, Kind),
    RaceModel(usize, Option<Model>),
    RaceStart,
    RaceRepo(String, bool),
}

fn send(message: NewMsg) -> Msg {
    Msg::StartUi(StartMsg::New(message))
}

/// The projects the filter keeps: names that start with it first, then names that hold it.
pub fn matches(app: &App, query: &str) -> Vec<Project> {
    let all = super::sidebar::projects(app);
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return all;
    }
    let (mut starts, mut holds) = (Vec::new(), Vec::new());
    for project in all {
        let name = project.name.to_lowercase();
        if name.starts_with(&needle) {
            starts.push(project);
        } else if name.contains(&needle) {
            holds.push(project);
        }
    }
    starts.append(&mut holds);
    starts
}

/// The agent a project starts with: the one picked in the dialog, else the project's own.
pub fn agent_of(dialog: &NewDialog, project: &Project) -> Kind {
    let picked = dialog.agents.iter().find(|(id, _)| *id == project.id);
    picked.map(|(_, kind)| *kind).unwrap_or_else(|| {
        project
            .extra
            .get("defaultAgent")
            .and_then(|value| value.as_str())
            .and_then(crate::settings_start::agent_of)
            .filter(|kind| *kind != Kind::Shell)
            .unwrap_or(Kind::Claude)
    })
}

fn selected(app: &App) -> Option<(Project, Kind)> {
    let dialog = app.start.new.as_ref()?;
    let project = matches(app, &dialog.query)
        .into_iter()
        .nth(dialog.selected)?;
    let agent = agent_of(dialog, &project);
    Some((project, agent))
}

fn pick_agent(app: &mut App, id: String, kind: Kind) {
    let Some(dialog) = app.start.new.as_mut() else {
        return;
    };
    dialog.agents.retain(|(known, _)| *known != id);
    dialog.agents.push((id, kind));
    dialog.chat = None;
}

/// Looks for files the selected project's worktrees would miss, once per selection.
fn inspect(app: &mut App) -> Task<Msg> {
    let Some((project, _)) = selected(app) else {
        return Task::none();
    };
    let Some(dialog) = app.start.new.as_mut() else {
        return Task::none();
    };
    if dialog
        .suggestion
        .as_ref()
        .is_some_and(|(id, _)| *id == project.id)
    {
        return Task::none();
    }
    dialog.suggestion = Some((project.id.clone(), Vec::new()));
    dialog.problem = None;
    let prompted = project
        .extra
        .get("worktreeSetup")
        .and_then(|setup| setup.get("prompted"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if prompted || project.folder.is_empty() || !is_local(Path::new(&project.folder)) {
        return Task::none();
    }
    let (id, folder) = (project.id, project.folder);
    crate::work::perform(
        async move {
            let mut checkouts = dawsha_workspace::MainCheckouts::new();
            dawsha_workspace::inspect_worktree_setup(&mut checkouts, &folder, Instant::now())
                .map(|found| {
                    if found.exists {
                        Vec::new()
                    } else {
                        found.suggestions
                    }
                })
                .unwrap_or_default()
        },
        move |found| send(NewMsg::Inspected(id.clone(), found)),
    )
}

/// Saves that the person answered the suggestion for this project.
fn answered(app: &mut App, id: &str) {
    let Some(project) = super::sidebar::projects(app)
        .into_iter()
        .find(|p| p.id == id)
    else {
        return;
    };
    change_settings(app, |settings| {
        let saved = &mut settings.sidebar.projects;
        if !saved.iter().any(|p| p.id == project.id) {
            saved.push(project.clone());
        }
        if let Some(entry) = saved.iter_mut().find(|p| p.id == project.id) {
            let setup = entry
                .extra
                .entry("worktreeSetup")
                .or_insert_with(|| serde_json::json!({}));
            if let Some(setup) = setup.as_object_mut() {
                setup.insert("prompted".into(), true.into());
            }
        }
    });
}

fn open(app: &mut App) -> Task<Msg> {
    app.show_new = false;
    app.show_resume = false;
    app.show_more = false;
    app.show_folders = false;
    app.start.new = Some(NewDialog::default());
    Task::batch([
        iced::widget::operation::focus(Id::new(SEARCH_ID)),
        check_agents(app),
        inspect(app),
        probe_race_repo(app),
        super::chat_box::read_models(app),
    ])
}

/// Turns the agents' side of the dialog into the form for one task and several agents, or back.
fn show_race(app: &mut App, show: bool) -> Task<Msg> {
    let ready: Vec<Kind> = AGENTS
        .into_iter()
        .filter(|kind| super::start_chat::installed(app, *kind))
        .collect();
    let Some(dialog) = app.start.new.as_mut() else {
        return Task::none();
    };
    dialog.race_form = show;
    dialog.race_error = None;
    if !show {
        return iced::widget::operation::focus(Id::new(SEARCH_ID));
    }
    if dialog.race_agents.is_empty() {
        dialog.race_agents = (0..2)
            .map(|at| RaceAgentDraft {
                kind: ready
                    .get(at)
                    .or(ready.first())
                    .copied()
                    .unwrap_or(Kind::Claude),
                model: None,
            })
            .collect();
    }
    iced::widget::operation::focus(Id::new(RACE_TASK_ID))
}

fn probe_race_repo(app: &mut App) -> Task<Msg> {
    let Some((project, _)) = selected(app) else {
        return Task::none();
    };
    let folder = project.folder;
    let id = project.id;
    crate::work::perform(
        async move { dawsha_git::repo_root(&folder).is_some() },
        move |found| send(NewMsg::RaceRepo(id.clone(), found)),
    )
}

fn start(app: &mut App, at: usize) -> Task<Msg> {
    let Some(dialog) = app.start.new.as_ref() else {
        return Task::none();
    };
    let Some(project) = matches(app, &dialog.query).into_iter().nth(at) else {
        return Task::none();
    };
    let kind = agent_of(dialog, &project);
    let worktree = dialog.worktree;
    let chat = dialog.chat;
    let account = super::own_account::picked(dialog.account.clone());
    let Some(index) = LAUNCHERS.iter().position(|(known, ..)| *known == kind) else {
        return Task::none();
    };
    if app.link.is_none() {
        app.status = "Not connected to the session supervisor.".into();
        return Task::none();
    }
    if !is_local(Path::new(&project.folder)) {
        app.status = "The project folder is not usable.".into();
        return Task::none();
    }
    let folder = match super::resume::checked_folder(&project.folder) {
        Ok(folder) => folder,
        Err(error) => {
            app.status = error;
            return Task::none();
        }
    };
    app.start.new = None;
    let what = Launch {
        index,
        folder: folder.clone(),
        kind,
        chat,
        full_access: false,
        account,
        prompt: None,
        model: None,
    };
    if !worktree {
        let shown = show_sessions(app);
        launch(app, what, folder, false);
        return shown;
    }
    app.status = "Making a worktree…".into();
    let short = crate::worktree_launch::short_id(SystemTime::now());
    crate::work::perform(
        async move { crate::worktree_launch::create_worktree(&folder, &short, None) },
        move |result| Msg::StartUi(StartMsg::Made(what.clone(), result)),
    )
}

pub(super) fn update(app: &mut App, message: NewMsg) -> Task<Msg> {
    match message {
        NewMsg::Open => return open(app),
        NewMsg::Close => app.start.new = None,
        NewMsg::Query(query) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.query = query;
                dialog.selected = 0;
            }
            let found = inspect(app);
            return Task::batch([found, probe_race_repo(app)]);
        }
        NewMsg::Hover(at) => {
            if let Some(dialog) = app.start.new.as_mut() {
                if dialog.selected == at {
                    return Task::none();
                }
                dialog.selected = at;
                dialog.chat = None;
            }
            let found = inspect(app);
            return Task::batch([found, probe_race_repo(app)]);
        }
        NewMsg::Agent(kind) => {
            if let Some((project, _)) = selected(app) {
                pick_agent(app, project.id, kind);
            }
        }
        NewMsg::Chat(chat) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.chat = Some(chat);
            }
        }
        NewMsg::Worktree(on) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.worktree = on;
            }
        }
        NewMsg::Account(account) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.account = account;
            }
        }
        NewMsg::Start(at) => return start(app, at),
        NewMsg::Resume => {
            app.start.new = None;
            return super::update(app, Msg::ToggleResume);
        }
        NewMsg::SavePreset => {
            let Some((project, agent)) = selected(app) else {
                return Task::none();
            };
            let worktree = app.start.new.as_ref().is_some_and(|d| d.worktree);
            app.start.new = None;
            super::presets::ask_save_of(app, &project, agent, worktree);
        }
        NewMsg::SetupOpen => {
            let Some((project, _)) = selected(app) else {
                return Task::none();
            };
            app.start.new = None;
            let used = super::update(app, Msg::UseFolder(project.folder));
            let settings = if app.show_settings {
                Task::none()
            } else {
                super::update(app, Msg::ToggleSettings)
            };
            let section = super::update(
                app,
                Msg::SettingsSectionChanged(super::SettingsSection::ProjectSetup),
            );
            return Task::batch([used, settings, section]);
        }
        NewMsg::AddProject => {
            app.start.new = None;
            return super::update(app, Msg::PickFolder);
        }
        NewMsg::Inspected(id, found) => {
            if let Some(dialog) = app.start.new.as_mut() {
                if dialog.suggestion.as_ref().is_some_and(|(at, _)| *at == id) {
                    dialog.suggestion = Some((id, found));
                }
            }
        }
        NewMsg::SaveSuggestion => {
            let Some((id, files)) = app.start.new.as_ref().and_then(|d| d.suggestion.clone())
            else {
                return Task::none();
            };
            let folder = super::sidebar::projects(app)
                .into_iter()
                .find(|p| p.id == id)
                .map(|p| p.folder);
            let Some(folder) = folder else {
                return Task::none();
            };
            let saved = dawsha_workspace::save_worktree_setup(
                &mut app.setup_checkouts,
                &folder,
                &format!("{}\n", files.join("\n")),
                Instant::now(),
            );
            match saved {
                Ok(()) => return update(app, NewMsg::DismissSuggestion),
                Err(error) => {
                    if let Some(dialog) = app.start.new.as_mut() {
                        dialog.problem = Some(error);
                    }
                }
            }
        }
        NewMsg::DismissSuggestion => {
            let Some(id) = app
                .start
                .new
                .as_ref()
                .and_then(|d| d.suggestion.as_ref())
                .map(|(id, _)| id.clone())
            else {
                return Task::none();
            };
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.suggestion = Some((id.clone(), Vec::new()));
            }
            answered(app, &id);
        }
        NewMsg::RaceForm(show) => return show_race(app, show),
        NewMsg::RaceTask(action) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.race_task.perform(action);
                dialog.race_error = None;
            }
        }
        NewMsg::RaceAdd => {
            if let Some(dialog) = app.start.new.as_mut() {
                if dialog.race_agents.len() < 3 {
                    dialog.race_agents.push(RaceAgentDraft::default());
                }
            }
        }
        NewMsg::RaceRemove(at) => {
            if let Some(dialog) = app.start.new.as_mut() {
                if dialog.race_agents.len() > 2 && at < dialog.race_agents.len() {
                    dialog.race_agents.remove(at);
                }
            }
        }
        NewMsg::RaceAgent(at, kind) => {
            if let Some(slot) = app
                .start
                .new
                .as_mut()
                .and_then(|d| d.race_agents.get_mut(at))
            {
                slot.kind = kind;
                slot.model = None;
            }
        }
        NewMsg::RaceModel(at, model) => {
            if let Some(slot) = app
                .start
                .new
                .as_mut()
                .and_then(|d| d.race_agents.get_mut(at))
            {
                slot.model = model;
            }
        }
        NewMsg::RaceStart => return super::race::start_from_new(app),
        NewMsg::RaceRepo(id, found) => {
            if let Some(dialog) = app.start.new.as_mut() {
                dialog.race_repo = Some((id, found));
            }
        }
    }
    Task::none()
}

/// The dialog's keys: arrows move the project, Tab the agent, Enter starts and Ctrl+R resumes.
pub(super) fn key(app: &mut App, key: &Key, modifiers: Modifiers) -> Task<Msg> {
    let count = app
        .start
        .new
        .as_ref()
        .map_or(0, |dialog| matches(app, &dialog.query).len());
    // The keys belong to the task while it is written: Enter is a new line and starts nothing.
    if app
        .start
        .new
        .as_ref()
        .is_some_and(|dialog| dialog.race_form)
    {
        return Task::none();
    }
    match key {
        Key::Character(c) if c.eq_ignore_ascii_case("r") && modifiers.control() => {
            update(app, NewMsg::Resume)
        }
        Key::Named(Named::ArrowDown | Named::ArrowUp) if count > 0 => {
            let at = app.start.new.as_ref().map_or(0, |d| d.selected);
            let step = if *key == Key::Named(Named::ArrowDown) {
                1
            } else {
                count - 1
            };
            update(app, NewMsg::Hover((at + step) % count))
        }
        Key::Named(Named::Enter) => {
            let at = app.start.new.as_ref().map_or(0, |d| d.selected);
            update(app, NewMsg::Start(at))
        }
        Key::Named(Named::Tab) if !modifiers.shift() => {
            if let Some((project, agent)) = selected(app) {
                let at = AGENTS.iter().position(|kind| *kind == agent).unwrap_or(0);
                pick_agent(app, project.id, AGENTS[(at + 1) % AGENTS.len()]);
            }
            Task::none()
        }
        _ => Task::none(),
    }
}
