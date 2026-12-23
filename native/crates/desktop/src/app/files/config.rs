//! Config pane and checkout list requests for Files.

use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use dawsha_core::local_path::{is_local, stays_local};
use dawsha_services::run_paths::plain_path;
use iced::Task;
use std::path::Path;
use std::time::Duration;

const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// Handles Config and checkout list messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::ConfigRefresh => return Some(refresh_config(app)),
        FilesMsg::ConfigLoaded(result) => {
            app.files.config.error = result.as_ref().err().cloned();
            app.files.config.files = result.unwrap_or_default();
            app.files.config.revealed.clear();
            let environment = app.files.config.environment.clone();
            let names = crate::file_config::environments(&app.files.config.files);
            app.files.config.environment = if names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&environment))
            {
                environment
            } else {
                crate::file_config::default_environment(&app.files.config.files)
            };
        }
        FilesMsg::ConfigEnvironment(environment) => app.files.config.environment = environment,
        FilesMsg::ConfigFilter(filter) => app.files.config.filter = filter,
        FilesMsg::ConfigReveal(path, key, line) => {
            let Some(folder) = app.files.folder.clone() else {
                return Some(Task::none());
            };
            let result_path = path.clone();
            return Some(crate::work::perform(
                async move { crate::file_config::reveal_config(&folder, &path, &key, line) },
                move |result| Msg::Files(FilesMsg::ConfigRevealed(result_path, line, result)),
            ));
        }
        FilesMsg::ConfigRevealed(path, line, result) => match result {
            Ok(value) => {
                app.files.config.revealed.insert((path, line), value);
            }
            Err(error) => app.files.notice = Some(error),
        },
        FilesMsg::WorkspacesRefresh => return Some(refresh_workspaces(app)),
        FilesMsg::WorkspacesLoaded(result) => match result {
            Ok((git, entries)) => {
                app.files.workspaces.git = git;
                app.files.workspaces.entries = entries;
                app.files.workspaces.error = None;
                if app.files.location_menu.is_some() {
                    return Some(worktree_changes(&app.files.workspaces.entries));
                }
            }
            Err(error) => {
                app.files.workspaces.error = Some(error);
                app.files.workspaces.entries.clear();
            }
        },
        FilesMsg::WorkspacesChanged(changed) => app.files.workspaces.changed = changed,
        FilesMsg::WorkspaceSelect(path) => {
            let Some(folder) = app.files.folder.clone() else {
                return Some(Task::none());
            };
            return Some(crate::work::perform(
                async move { validate_checkout(&folder, &path) },
                |result| Msg::Files(FilesMsg::WorkspaceSelected(result)),
            ));
        }
        FilesMsg::WorkspaceSelected(Ok(folder)) => {
            let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
            app.files_choice = Some((session, folder.clone()));
            if app.files.set_folder(Some(folder)) {
                app.files.config = Default::default();
                app.files.workspaces = Default::default();
                return Some(super::refresh(app));
            }
        }
        FilesMsg::WorkspaceSelected(Err(error)) => app.files.workspaces.error = Some(error),
        _ => return None,
    }
    Some(Task::none())
}

/// Asks Git which of the listed checkouts have changes.
fn worktree_changes(entries: &[crate::files_ui::CheckoutEntry]) -> Task<Msg> {
    let folders: Vec<String> = entries
        .iter()
        .filter(|entry| !entry.unavailable)
        .map(|entry| entry.folder.clone())
        .collect();
    crate::work::perform(
        async move {
            folders
                .into_iter()
                .filter(|folder| {
                    let status = ["--no-optional-locks", "status", "--porcelain", "-z"];
                    dawsha_git::run_git(Path::new(folder), &status, GIT_TIMEOUT)
                        .is_ok_and(|run| run.status.success() && !run.stdout.is_empty())
                })
                .collect()
        },
        |changed| Msg::Files(FilesMsg::WorkspacesChanged(changed)),
    )
}

/// A checkout's folder as Dawsha names it elsewhere. A path Git names on another machine, or through
/// a link to one, is left as it is and never touched.
fn checkout_folder(path: &str) -> Option<String> {
    let path = Path::new(path);
    if !is_local(path) || !stays_local(path) {
        return None;
    }
    let full = std::fs::canonicalize(path).ok()?;
    full.is_dir()
        .then(|| plain_path(full).to_string_lossy().into_owned())
}

/// Loads config files for the selected checkout.
pub(super) fn refresh_config(app: &App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::done(Msg::Files(FilesMsg::ConfigLoaded(Ok(Vec::new()))));
    };
    crate::work::perform(
        async move { crate::file_config::read_config(&folder) },
        |result| Msg::Files(FilesMsg::ConfigLoaded(result)),
    )
}

/// Loads Git's worktree list for the selected checkout.
pub(super) fn refresh_workspaces(app: &App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::done(Msg::Files(FilesMsg::WorkspacesLoaded(Ok((
            false,
            Vec::new(),
        )))));
    };
    crate::work::perform(async move { read_worktrees(&folder) }, |result| {
        Msg::Files(FilesMsg::WorkspacesLoaded(result))
    })
}

pub(super) fn read_worktrees(
    folder: &str,
) -> Result<(bool, Vec<crate::files_ui::CheckoutEntry>), String> {
    let output = dawsha_git::run_git(
        Path::new(folder),
        &["worktree", "list", "--porcelain", "-z"],
        GIT_TIMEOUT,
    )?;
    if !output.status.success() {
        let full = std::fs::canonicalize(folder)
            .map_err(|_| "The project folder is unavailable.".to_string())?;
        return Ok((
            false,
            vec![crate::files_ui::CheckoutEntry {
                folder: full.to_string_lossy().into_owned(),
                branch: String::new(),
                head: String::new(),
                detached: false,
                unavailable: false,
                main: true,
                locked: false,
            }],
        ));
    }
    let mut entries = Vec::new();
    let mut current: Option<crate::files_ui::CheckoutEntry> = None;
    for field in String::from_utf8_lossy(&output.stdout).split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            let folder = checkout_folder(path);
            current = Some(crate::files_ui::CheckoutEntry {
                unavailable: folder.is_none(),
                folder: folder.unwrap_or_else(|| path.to_string()),
                branch: String::new(),
                head: String::new(),
                detached: false,
                main: entries.is_empty(),
                locked: false,
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(head) = field.strip_prefix("HEAD ") {
                entry.head = head.to_string();
            } else if let Some(branch) = field.strip_prefix("branch ") {
                entry.branch = branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .to_string();
            } else if field == "detached" {
                entry.detached = true;
            } else if field == "locked" || field.starts_with("locked ") {
                entry.locked = true;
            } else if field == "prunable" || field.starts_with("prunable ") {
                entry.unavailable = true;
            }
        }
    }
    if let Some(entry) = current {
        entries.push(entry);
    }
    Ok((true, entries))
}

fn validate_checkout(folder: &str, requested: &str) -> Result<String, String> {
    let requested = checkout_folder(requested)
        .ok_or_else(|| "That checkout is no longer available.".to_string())?;
    let (_, rows) = read_worktrees(folder)?;
    rows.into_iter()
        .find_map(|row| (!row.unavailable && row.folder == requested).then_some(row.folder))
        .ok_or_else(|| "Choose a checkout listed for this project.".to_string())
}
