//! Polls pane Git folders independently for branch chips, without blocking the window thread.

use crate::app::{App, Msg, PaneGitStatus};
use iced::Task;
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
    app.pane_git_status
        .retain(|folder, _| present.contains(folder));
    app.pane_git_loading
        .retain(|folder| present.contains(folder));
    let tasks = folders
        .into_iter()
        .filter(|folder| app.pane_git_loading.insert(folder.clone()))
        .map(|folder| {
            let worker_folder = folder.clone();
            Task::perform(
                async move {
                    let result = read_on_worker(move || dawsha_git::repo_status(&worker_folder))
                        .await
                        .unwrap_or_else(Err);
                    match result {
                        Ok(status) => PaneGitStatus::Ready(status),
                        Err(error) if error.to_lowercase().contains("not a git repository") => {
                            PaneGitStatus::NotRepository
                        }
                        Err(error) => PaneGitStatus::Failed(error),
                    }
                },
                move |result| Msg::PaneGitStatusDone(folder, result),
            )
        })
        .collect::<Vec<_>>();
    Task::batch(tasks)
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
        app.pane_git_status.insert(folder, status);
    } else {
        app.pane_git_status.remove(&folder);
    }
}
