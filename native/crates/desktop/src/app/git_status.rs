//! Polls pane Git folders away from the window thread for branch chips.

use crate::app::{App, Msg};
use iced::Task;
use std::collections::HashSet;
use std::time::{Duration, Instant};

const REFRESH_EVERY: Duration = Duration::from_secs(5);

/// Starts a bounded Git status poll only when its timer is due.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.pane_git_loading || app.pane_git_due.is_some_and(|due| due > now) {
        return Task::none();
    }
    app.pane_git_due = Some(now + REFRESH_EVERY);
    let folders: HashSet<String> = app
        .panes
        .iter()
        .filter_map(|pane| pane.launch.as_ref().map(|launch| launch.cwd.clone()))
        .filter(|folder| !folder.is_empty())
        .collect();
    app.pane_git_status
        .retain(|folder, _| folders.contains(folder));
    if folders.is_empty() {
        return Task::none();
    }
    app.pane_git_loading = true;
    Task::perform(
        async move {
            folders
                .into_iter()
                .map(|folder| {
                    let status = dawsha_git::repo_status(&folder);
                    (folder, status)
                })
                .collect()
        },
        Msg::PaneGitStatusDone,
    )
}

/// Applies only results for folders still represented by an open pane.
pub(super) fn loaded(
    app: &mut App,
    statuses: Vec<(String, Result<dawsha_git::RepoStatus, String>)>,
) {
    app.pane_git_loading = false;
    let folders: HashSet<String> = app
        .panes
        .iter()
        .filter_map(|pane| pane.launch.as_ref().map(|launch| launch.cwd.clone()))
        .collect();
    app.pane_git_status
        .retain(|folder, _| folders.contains(folder));
    for (folder, status) in statuses {
        if folders.contains(&folder) {
            app.pane_git_status.insert(folder, status);
        }
    }
}
