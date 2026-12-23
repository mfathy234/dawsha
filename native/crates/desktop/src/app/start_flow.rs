//! Starting sessions: the New session dialog, a new Relay chat, the first run and the guided tour.

use super::start_new::{NewDialog, NewMsg};
use super::start_relay::{RelayDialog, RelayMsg};
use super::start_tour::{Tour, TourMsg};
use super::{change_settings, App, Msg};
use crate::file_actions::{run_file_action, FileAction};
use crate::pane::Kind;
use crate::settings::Settings;
use dawsha_workspace::SessionWorktree;
use iced::Task;
use std::path::Path;

/// How one launch differs from the settings. It is kept until a launch in its folder takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOverride {
    pub cwd: String,
    pub kind: Kind,
    pub chat: Option<bool>,
    pub full_access: bool,
}

#[derive(Default)]
pub struct StartState {
    pub new: Option<NewDialog>,
    pub relay: Option<RelayDialog>,
    pub tour: Option<Tour>,
    pub overrides: Vec<LaunchOverride>,
}

/// A worktree asked for by one of the dialogs, and what to start in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub index: usize,
    pub folder: String,
    pub kind: Kind,
    pub chat: Option<bool>,
    pub full_access: bool,
    pub prompt: Option<String>,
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
    Relay(RelayMsg),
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
        StartMsg::Relay(message) => super::start_relay::update(app, message),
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

/// Keeps `over` for its launch, in place of one an abandoned launch left for the same folder.
fn wait(waiting: &mut Vec<LaunchOverride>, over: LaunchOverride) {
    waiting.retain(|old| old.kind != over.kind || old.cwd != over.cwd);
    waiting.push(over);
}

/// The override waiting for a launch of `kind` in `cwd`.
pub(super) fn take_override(app: &mut App, cwd: &str, kind: Kind) -> Option<LaunchOverride> {
    take(&mut app.start.overrides, cwd, kind)
}

fn take(waiting: &mut Vec<LaunchOverride>, cwd: &str, kind: Kind) -> Option<LaunchOverride> {
    let at = waiting
        .iter()
        .position(|over| over.kind == kind && over.cwd == cwd)?;
    Some(waiting.remove(at))
}

/// Starts what a dialog asked for in `cwd`, with its first prompt.
pub(super) fn launch(app: &mut App, launch: Launch, cwd: String, worktree: bool) {
    wait(
        &mut app.start.overrides,
        LaunchOverride {
            cwd: cwd.clone(),
            kind: launch.kind,
            chat: launch.chat,
            full_access: launch.full_access,
        },
    );
    if worktree {
        super::worktree_flow::launch_in_worktree(
            app,
            launch.index,
            &launch.folder,
            cwd,
            launch.prompt,
        );
    } else {
        super::worktree_flow::start_agent(app, launch.index, cwd, launch.prompt);
    }
}

/// The views a new pane appears in; from any other view the grid is opened.
pub(super) fn show_sessions(app: &mut App) -> Task<Msg> {
    super::background::close_settings(app);
    if super::sessions::is_sessions(app.layout) {
        return Task::none();
    }
    super::update(app, Msg::SetLayout(super::Layout::Grid))
}

fn made(app: &mut App, launch_of: Launch, result: Result<SessionWorktree, String>) -> Task<Msg> {
    match result {
        Ok(made) => {
            app.status = crate::worktree_launch::started_text(&made.branch);
            app.start.relay = None;
            let shown = show_sessions(app);
            launch(app, launch_of, made.path, true);
            shown
        }
        Err(error) => {
            match app.start.relay.as_mut() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_access_reaches_only_the_launch_it_was_ticked_for_and_only_once() {
        let over = |full_access| LaunchOverride {
            cwd: "C:/work/app".into(),
            kind: Kind::Claude,
            chat: None,
            full_access,
        };
        let mut waiting = Vec::new();
        wait(&mut waiting, over(true));
        assert!(take(&mut waiting, "C:/work/other", Kind::Claude).is_none());
        assert!(take(&mut waiting, "C:/work/app", Kind::Codex).is_none());
        wait(&mut waiting, over(false));
        let taken = take(&mut waiting, "C:/work/app", Kind::Claude);
        assert_eq!(taken.map(|over| over.full_access), Some(false));
        assert!(waiting.is_empty());
    }
}
