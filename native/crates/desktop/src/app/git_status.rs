//! Polls pane Git folders independently for branch chips, without blocking the window thread.

use crate::app::{App, Msg, PaneGitStatus};
use iced::Task;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

const REFRESH_EVERY: Duration = Duration::from_secs(5);
const MAX_READERS: usize = 4;

static READERS: OnceLock<Arc<Semaphore>> = OnceLock::new();

/// Runs one status reader on Tokio's blocking pool so slow folders cannot hold up the window.
pub async fn read_on_worker<T, F>(reader: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let permit = READERS
        .get_or_init(|| Arc::new(Semaphore::new(MAX_READERS)))
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "Could not start a Git status reader.".to_string())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        reader()
    })
    .await
    .map_err(|_| "Could not read Git status.".to_string())
}

/// Starts one worker per known repository when the visible window's timer is due.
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
    app.pane_git_roots
        .retain(|folder, _| present.contains(folder));
    app.pane_git_status.retain(|key, _| {
        present.contains(key) || app.pane_git_roots.values().any(|root| root == key)
    });
    app.pane_git_loading
        .retain(|folder| present.contains(folder));
    let running_roots = app
        .pane_git_loading
        .iter()
        .filter_map(|folder| app.pane_git_roots.get(folder).cloned())
        .collect::<HashSet<_>>();
    let mut grouped = HashMap::<String, Vec<String>>::new();
    for folder in folders {
        if let Some(root) = app.pane_git_roots.get(&folder) {
            if running_roots.contains(root) {
                continue;
            }
        }
        if !app.pane_git_loading.insert(folder.clone()) {
            continue;
        }
        let key = app
            .pane_git_roots
            .get(&folder)
            .cloned()
            .unwrap_or_else(|| format!("folder:{folder}"));
        grouped.entry(key).or_default().push(folder);
    }
    let jobs = grouped.into_values().map(|pending| {
        let failed_folders = pending.clone();
        crate::work::perform(
            async move {
                read_on_worker(move || read_status_batch(pending))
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
    });
    Task::batch(jobs)
}

/// Resolves current roots and reads each repository status once for the supplied folders.
pub fn read_status_batch(folders: Vec<String>) -> Vec<(String, PaneGitStatus)> {
    let mut roots = HashMap::<String, PaneGitStatus>::new();
    let mut results = Vec::with_capacity(folders.len());
    for folder in folders {
        let status = if let Some(root) = dawsha_git::repo_root(&folder) {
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
        let previous_root = app.pane_git_roots.get(&folder).cloned();
        match &status {
            PaneGitStatus::Ready(repository) => {
                app.pane_git_roots.insert(folder, repository.root.clone());
                app.pane_git_status.insert(repository.root.clone(), status);
                remove_unused_root(app, previous_root.as_deref());
            }
            PaneGitStatus::NotRepository | PaneGitStatus::Failed(_) => {
                app.pane_git_roots.remove(&folder);
                app.pane_git_status.insert(folder.clone(), status);
                remove_unused_root(app, previous_root.as_deref());
            }
        }
    } else {
        let previous_root = app.pane_git_roots.get(&folder).cloned();
        app.pane_git_roots.remove(&folder);
        app.pane_git_status.remove(&folder);
        remove_unused_root(app, previous_root.as_deref());
    }
}

fn remove_unused_root(app: &mut App, root: Option<&str>) {
    let Some(root) = root else {
        return;
    };
    if !app.pane_git_roots.values().any(|current| current == root) {
        app.pane_git_status.remove(root);
    }
}
