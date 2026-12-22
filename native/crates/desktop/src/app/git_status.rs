//! Polls pane Git folders independently for branch chips, without blocking the window thread.

use crate::app::{App, Msg, PaneGitStatus};
use iced::Task;
use std::collections::HashMap;
use std::collections::HashSet;
use std::time::{Duration, Instant};

const REFRESH_EVERY: Duration = Duration::from_secs(5);

/// Runs one status reader on Tokio's blocking pool so slow folders cannot hold up the window.
pub async fn read_on_worker<T, F>(reader: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tokio::task::spawn_blocking(reader)
        .await
        .map_err(|_| "Could not read Git status.".to_string())
}

/// Starts one bounded worker per repository when the visible window's timer is due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if !app.window_visible {
        app.pane_git_due = None;
        return Task::none();
    }
    if app.pane_git_due.is_some_and(|due| due > now) {
        return Task::none();
    }
    app.pane_git_due = Some(now + REFRESH_EVERY);
    let mut folders = Vec::new();
    if let Some(folder) = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
        .filter(|folder| !folder.is_empty())
    {
        folders.push(folder);
    }
    for folder in app
        .panes
        .iter()
        .filter_map(|pane| pane.launch.as_ref().map(|launch| launch.cwd.clone()))
        .filter(|folder| !folder.is_empty())
    {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let present: HashSet<String> = folders.iter().cloned().collect();
    app.pane_git_status.retain(|key, _| {
        present.contains(key) || app.pane_git_roots.values().any(|root| root == key)
    });
    app.pane_git_roots
        .retain(|folder, _| present.contains(folder));
    app.pane_git_loading
        .retain(|folder| present.contains(folder));
    let pending = folders
        .into_iter()
        .filter(|folder| {
            let already_loaded = app
                .pane_git_roots
                .get(folder)
                .is_some_and(|root| app.pane_git_status.contains_key(root));
            !already_loaded && app.pane_git_loading.insert(folder.clone())
        })
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return Task::none();
    }
    let failed_folders = pending.clone();
    let known_roots = app
        .pane_git_roots
        .iter()
        .filter_map(|(folder, root)| {
            app.pane_git_status
                .get(root)
                .cloned()
                .map(|status| (folder.clone(), (root.clone(), status)))
        })
        .collect::<HashMap<_, _>>();
    Task::perform(
        async move {
            read_on_worker(move || read_status_batch(pending, known_roots))
                .await
                .unwrap_or_else(|error| {
                    failed_folders
                        .into_iter()
                        .map(|folder| (folder, PaneGitStatus::Failed(error.clone())))
                        .collect()
                })
        },
        Msg::PaneGitStatusBatchDone,
    )
}

fn read_status_batch(
    folders: Vec<String>,
    known: HashMap<String, (String, PaneGitStatus)>,
) -> Vec<(String, PaneGitStatus)> {
    let mut roots = HashMap::<String, PaneGitStatus>::new();
    let mut results = Vec::with_capacity(folders.len());
    for folder in folders {
        let status = if let Some((root, status)) = known.get(&folder) {
            roots.insert(root.clone(), status.clone());
            status.clone()
        } else if let Some(root) = dawsha_git::repo_root(&folder) {
            roots
                .entry(root.clone())
                .or_insert_with(|| {
                    dawsha_git::repo_status_typed(&root).map_or_else(
                        |error| match error {
                            dawsha_git::RepoStatusError::NotRepository => {
                                PaneGitStatus::NotRepository
                            }
                            dawsha_git::RepoStatusError::Failed(error) => {
                                PaneGitStatus::Failed(error)
                            }
                        },
                        PaneGitStatus::Ready,
                    )
                })
                .clone()
        } else {
            PaneGitStatus::NotRepository
        };
        results.push((folder, status));
    }
    results
}

/// Applies one folder's result, dropping it when no open pane still uses that folder.
pub(super) fn loaded(app: &mut App, folder: String, status: PaneGitStatus) {
    app.pane_git_loading.remove(&folder);
    let present = app.panes.iter().any(|pane| {
        pane.launch
            .as_ref()
            .is_some_and(|launch| launch.cwd == folder)
    });
    if present {
        match &status {
            PaneGitStatus::Ready(repository) => {
                app.pane_git_roots.insert(folder, repository.root.clone());
                app.pane_git_status.insert(repository.root.clone(), status);
            }
            PaneGitStatus::NotRepository | PaneGitStatus::Failed(_) => {
                app.pane_git_status.insert(folder, status);
            }
        }
    } else {
        app.pane_git_roots.remove(&folder);
        app.pane_git_status.remove(&folder);
    }
}
