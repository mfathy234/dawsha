//! "Merge back…": the dialog of a session in a worktree Dawsha made. Git runs off the window's thread.

use super::{App, Msg};
use crate::pane::Pane;
use crate::worktrees_ui::folder_name;
use dawsha_core::local_path::is_local;
use dawsha_workspace::{
    is_own_worktree, merge_overview, merge_refusal, merge_worktree, remove_merged_worktree,
    MergeOverview,
};
use iced::Task;
use std::path::Path;

const RUNNING: &str =
    "Its session is still running. Close the session first, then remove the worktree.";

/// The open Merge back dialog.
#[derive(Debug, Clone)]
pub struct MergeDialog {
    pub path: String,
    pub overview: Option<MergeOverview>,
    pub message: String,
    pub busy: bool,
    pub error: Option<String>,
    /// What the last merge or pull request answered.
    pub done: Option<String>,
    /// The overview the removal confirmation names; None while it is not asked.
    pub removing: Option<MergeOverview>,
}

#[derive(Debug, Clone)]
pub enum MergeMsg {
    Open(u64),
    Read(String, Result<MergeOverview, String>),
    Message(String),
    Commit,
    Merge,
    PullRequest,
    /// A commit, merge or pull request ended, with the words to show.
    Ran(String, Result<Option<String>, String>),
    Remove,
    RemoveAsk(String, Result<MergeOverview, String>),
    RemoveConfirm,
    RemoveCancel,
    Removed(String, Result<(), String>),
    Close,
}

fn wrap(message: MergeMsg) -> Msg {
    Msg::Merge(message)
}

/// The worktree Dawsha made that a pane works in, when it has one.
pub fn pane_worktree(pane: &Pane) -> Option<String> {
    let folder = pane.launch.as_ref()?.cwd.trim_end_matches(['\\', '/']);
    (is_own_worktree(folder) && is_local(Path::new(folder))).then(|| folder.to_string())
}

/// Whether a running session works in `folder` or below it.
pub(super) fn running_in(app: &App, folder: &str) -> bool {
    let plain = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let root = plain(folder);
    app.panes.iter().any(|pane| {
        !pane.ended()
            && pane.launch.as_ref().is_some_and(|launch| {
                let cwd = plain(&launch.cwd);
                cwd == root || cwd.starts_with(&format!("{root}/"))
            })
    })
}

fn read(path: String, message: fn(String, Result<MergeOverview, String>) -> MergeMsg) -> Task<Msg> {
    crate::work::perform(
        async move {
            let result = merge_overview(&path);
            (path, result)
        },
        move |(path, result)| wrap(message(path, result)),
    )
}

/// The open dialog of `path`; an answer for one closed since is dropped.
fn of<'a>(app: &'a mut App, path: &str) -> Option<&'a mut MergeDialog> {
    app.merge.as_mut().filter(|dialog| dialog.path == path)
}

fn open(app: &mut App, session: u64) -> Task<Msg> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session.0 == session);
    // The commit message starts as what the session is about, when it has a name of its own.
    let named = pane
        .filter(|pane| pane.mine.name.is_some() || pane.topic.is_some())
        .map(|pane| pane.name.clone())
        .unwrap_or_default();
    let Some(path) = pane.and_then(pane_worktree) else {
        app.status = "This session is not running in a worktree Dawsha made.".into();
        return Task::none();
    };
    app.sidebar.menu = None;
    app.merge = Some(MergeDialog {
        path: path.clone(),
        overview: None,
        message: named,
        busy: true,
        error: None,
        done: None,
        removing: None,
    });
    read(path, MergeMsg::Read)
}

fn run(
    app: &mut App,
    work: impl FnOnce(&str, &MergeDialog) -> Result<Option<String>, String> + Send + 'static,
) -> Task<Msg> {
    let Some(dialog) = app.merge.as_mut().filter(|dialog| !dialog.busy) else {
        return Task::none();
    };
    dialog.busy = true;
    dialog.error = None;
    dialog.done = None;
    let held = dialog.clone();
    crate::work::perform(
        async move {
            let result = work(&held.path, &held);
            (held.path, result)
        },
        |(path, result)| wrap(MergeMsg::Ran(path, result)),
    )
}

fn commit(path: &str, dialog: &MergeDialog) -> Result<Option<String>, String> {
    merge_overview(path)?;
    let paths: Vec<String> = dawsha_git::repo_status(path)?
        .info
        .files
        .into_iter()
        .map(|file| file.path)
        .collect();
    if paths.is_empty() {
        return Err("The worktree has no uncommitted files.".to_string());
    }
    super::files::scm_panel::commit_paths(path, &paths, &dialog.message).map(|_| None)
}

fn pull_request(path: &str, _dialog: &MergeDialog) -> Result<Option<String>, String> {
    let overview = merge_overview(path)?;
    let base = overview
        .base
        .ok_or("The main folder has no branch checked out.")?;
    let title = if overview.last_subject.is_empty() {
        overview.branch
    } else {
        overview.last_subject
    };
    match crate::delivery_load::create_pull_request(path, &title, "", &base, false) {
        dawsha_devops::flow::ActionResult::Done { message, url } => Ok(Some(match url {
            Some(url) => format!("{message} {url}"),
            None => message,
        })),
        dawsha_devops::flow::ActionResult::Refused { error } => Err(error),
    }
}

fn remove(app: &mut App) -> Task<Msg> {
    let Some(path) = app
        .merge
        .as_ref()
        .filter(|dialog| !dialog.busy)
        .map(|dialog| dialog.path.clone())
    else {
        return Task::none();
    };
    let running = running_in(app, &path);
    let Some(dialog) = app.merge.as_mut() else {
        return Task::none();
    };
    if running {
        dialog.error = Some(RUNNING.into());
        return Task::none();
    }
    dialog.busy = true;
    dialog.error = None;
    // Read again, so the confirmation names what is there now.
    read(path, MergeMsg::RemoveAsk)
}

fn remove_confirmed(app: &mut App) -> Task<Msg> {
    let Some(path) = app.merge.as_ref().map(|dialog| dialog.path.clone()) else {
        return Task::none();
    };
    let running = running_in(app, &path);
    let Some(dialog) = app.merge.as_mut() else {
        return Task::none();
    };
    let Some(named) = dialog.removing.take() else {
        return Task::none();
    };
    if running {
        dialog.error = Some(RUNNING.into());
        return Task::none();
    }
    dialog.busy = true;
    crate::work::perform(
        async move {
            let result = remove_merged_worktree(&path, named.ahead, named.worktree_dirty);
            (path, result)
        },
        |(path, result)| wrap(MergeMsg::Removed(path, result)),
    )
}

/// The commit message the box starts with.
fn default_message(branch: &str) -> String {
    format!("Work from preset {}", branch.trim_start_matches("preset/"))
}

pub(super) fn update(app: &mut App, message: MergeMsg) -> Task<Msg> {
    match message {
        MergeMsg::Open(session) => return open(app, session),
        MergeMsg::Read(path, result) => {
            if let Some(dialog) = of(app, &path) {
                dialog.busy = false;
                match result {
                    Ok(overview) => {
                        if dialog.message.is_empty() {
                            dialog.message = default_message(&overview.branch);
                        }
                        dialog.overview = Some(overview);
                    }
                    Err(error) => {
                        dialog.overview = None;
                        dialog.error = Some(error);
                    }
                }
            }
        }
        MergeMsg::Message(text) => {
            if let Some(dialog) = app.merge.as_mut() {
                dialog.message = text;
            }
        }
        MergeMsg::Commit => {
            if app
                .merge
                .as_ref()
                .is_some_and(|dialog| dialog.message.trim().is_empty())
            {
                if let Some(dialog) = app.merge.as_mut() {
                    dialog.error = Some("Enter a commit message.".into());
                }
                return Task::none();
            }
            return run(app, commit);
        }
        MergeMsg::Merge => {
            let refused = app
                .merge
                .as_ref()
                .and_then(|dialog| dialog.overview.as_ref())
                .is_none_or(|overview| merge_refusal(overview).is_some());
            if !refused {
                return run(app, |path, _| merge_worktree(path).map(Some));
            }
        }
        MergeMsg::PullRequest => return run(app, pull_request),
        MergeMsg::Ran(path, result) => {
            if let Some(dialog) = of(app, &path) {
                match result {
                    Ok(done) => dialog.done = done,
                    Err(error) => dialog.error = Some(error),
                }
                return read(path, MergeMsg::Read);
            }
        }
        MergeMsg::Remove => return remove(app),
        MergeMsg::RemoveAsk(path, result) => {
            if let Some(dialog) = of(app, &path) {
                dialog.busy = false;
                match result {
                    Ok(overview) => dialog.removing = Some(overview),
                    Err(error) => dialog.error = Some(error),
                }
            }
        }
        MergeMsg::RemoveConfirm => return remove_confirmed(app),
        MergeMsg::RemoveCancel => {
            if let Some(dialog) = app.merge.as_mut() {
                dialog.removing = None;
            }
        }
        MergeMsg::Removed(path, result) => match result {
            Ok(()) => {
                if of(app, &path).is_some() {
                    app.merge = None;
                }
                super::compare::forget_side(app, &path);
                app.status = format!("Removed {}.", folder_name(&path));
            }
            Err(error) => {
                app.status.clone_from(&error);
                if let Some(dialog) = of(app, &path) {
                    dialog.busy = false;
                    dialog.error = Some(error);
                }
            }
        },
        MergeMsg::Close => app.merge = None,
    }
    Task::none()
}
