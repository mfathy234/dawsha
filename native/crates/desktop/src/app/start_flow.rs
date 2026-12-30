//! Starting sessions: the New session dialog, a new chat, the first run and the guided tour.

use super::start_chat::{ChatDialog, ChatMsg};
use super::start_new::{NewDialog, NewMsg};
use super::start_tour::{Tour, TourMsg};
use super::{change_settings, App, Msg};
use crate::file_actions::{run_file_action, FileAction};
use crate::model_list::Choice;
use crate::pane::Kind;
use crate::settings::Settings;
use crate::worktree_setup::{Account, Opening};
use dawsha_models::start_args;
use dawsha_workspace::SessionWorktree;
use iced::Task;
use std::path::Path;

#[derive(Default)]
pub struct StartState {
    pub new: Option<NewDialog>,
    pub chat: Option<ChatDialog>,
    pub tour: Option<Tour>,
    /// The arguments for the next start in this folder.
    pub args: Vec<(String, Vec<String>)>,
    /// The models asked for, until their panes are there.
    pub made: Vec<(String, Choice)>,
}

/// A worktree asked for by one of the dialogs, and what to start in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub index: usize,
    pub folder: String,
    pub kind: Kind,
    pub chat: Option<bool>,
    pub full_access: bool,
    /// The Claude account picked; the main one is `Same(None)`.
    pub account: Account,
    pub prompt: Option<String>,
    /// The model picked for a new chat.
    pub model: Option<Choice>,
}

/// What the command palette does with the focused session's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFolder {
    VsCode,
    Explorer,
    Terminal,
}

#[derive(Debug, Clone)]
pub enum StartMsg {
    New(NewMsg),
    Chat(ChatMsg),
    Tour(TourMsg),
    /// Opens the setup guide on an empty install.
    FirstRun,
    /// The setup guide's Install button of one agent.
    Install(&'static str),
    PaneFolder(PaneFolder),
    Made(Launch, Result<SessionWorktree, String>),
}

pub(super) fn update(app: &mut App, message: StartMsg) -> Task<Msg> {
    match message {
        StartMsg::New(message) => super::start_new::update(app, message),
        StartMsg::Chat(message) => super::start_chat::update(app, message),
        StartMsg::Tour(message) => super::start_tour::update(app, message),
        StartMsg::FirstRun => {
            app.settings_screen.typed.guide = Some(None);
            check_agents(app)
        }
        StartMsg::Install(name) => install(app, name),
        StartMsg::PaneFolder(action) => pane_folder(app, action),
        StartMsg::Made(launch, result) => made(app, launch, result),
    }
}

/// Reads the installed agent versions once, for the dialogs that show them.
pub(super) fn check_agents(app: &mut App) -> Task<Msg> {
    if app.agent_versions.rows.is_empty() && !app.agent_versions.checking {
        return super::update(app, Msg::CheckAgentVersions);
    }
    Task::none()
}

/// Whether this is a first start with nothing saved yet, so the setup guide opens by itself.
pub fn first_run(settings: &Settings, warnings: &[String]) -> bool {
    warnings.is_empty()
        && !settings.more.onboarding_dismissed
        && settings.sidebar.projects.is_empty()
        && settings.folder.is_none()
        && settings.recent_folders.is_empty()
}

/// The guide was closed or used: it does not open by itself again.
pub(super) fn guide_closed(app: &mut App) {
    if !app.settings.more.onboarding_dismissed {
        change_settings(app, |settings| settings.more.onboarding_dismissed = true);
    }
}

fn install(app: &mut App, name: &'static str) -> Task<Msg> {
    let npm = crate::agent_versions::resolve_executable("npm").is_some();
    match crate::agent_update::install_plan(name, npm) {
        Ok(plan) => {
            app.agent_update.installs = true;
            app.agent_update.ask = Some(plan);
        }
        Err(why) => app.status = why,
    }
    Task::none()
}

fn pane_folder(app: &mut App, action: PaneFolder) -> Task<Msg> {
    let Some(cwd) = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
    else {
        return Task::none();
    };
    let action = match action {
        PaneFolder::Terminal => {
            let shown = show_sessions(app);
            super::launch::spawn_launcher(app, 0, Vec::new(), cwd);
            return shown;
        }
        PaneFolder::VsCode => FileAction::QuickOpenVsCode,
        PaneFolder::Explorer => FileAction::QuickOpen,
    };
    let run = run_file_action(&*app.file_launcher, Path::new(&cwd), None, &action);
    if let Err(error) = run {
        app.status = error;
    }
    Task::none()
}

/// Starts what a dialog asked for in `cwd`, with its first prompt.
pub(super) fn launch(app: &mut App, launch: Launch, cwd: String, worktree: bool) {
    let opening = Opening {
        chat: launch.chat,
        full_access: launch.full_access,
        capped: false,
        read_only: false,
        account: launch.account,
    };
    if let Some(choice) = launch.model {
        let args = start_args(&choice.model, choice.effort.as_deref(), None);
        app.start.args.retain(|(folder, _)| *folder != cwd);
        app.start.args.push((cwd.clone(), args));
        app.start.made.push((cwd.clone(), choice));
    }
    if worktree {
        super::worktree_flow::launch_in_worktree_as(
            app,
            launch.index,
            &launch.folder,
            cwd,
            launch.prompt,
            opening,
        );
    } else {
        super::worktree_flow::start_agent_as(app, launch.index, cwd, launch.prompt, opening);
    }
}

/// The views a new pane appears in; from any other view the one the person chose is opened.
pub(super) fn show_sessions(app: &mut App) -> Task<Msg> {
    super::background::close_settings(app);
    if super::sessions::is_sessions(app.layout) {
        return Task::none();
    }
    super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show))
}

fn made(app: &mut App, launch_of: Launch, result: Result<SessionWorktree, String>) -> Task<Msg> {
    match result {
        Ok(made) => {
            app.status = crate::worktree_launch::started_text(&made.branch);
            app.start.chat = None;
            let shown = show_sessions(app);
            launch(app, launch_of, made.path, true);
            shown
        }
        Err(error) => {
            match app.start.chat.as_mut() {
                Some(dialog) => {
                    dialog.busy = false;
                    dialog.error = Some(error);
                }
                None => app.status = error,
            }
            Task::none()
        }
    }
}
