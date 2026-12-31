//! The projects and sessions the sidebar lists, from the saved projects and the open panes.

use super::sidebar::pane_state;
use super::App;
use crate::frame::model::{sort_projects, zones, Session};
use crate::frame::project::Project;
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder a pane runs in; empty for the home folder.
fn folder_of(pane: &crate::pane::Pane) -> String {
    let folder = match pane.launch.as_ref() {
        Some(launch) => launch.cwd.as_str(),
        None => pane.folder.as_deref().unwrap_or_default(),
    };
    crate::recent::clean(folder).unwrap_or_default()
}

/// The project holding `folder`: the deepest one that is the folder or above it.
fn holder<'a>(projects: &'a [Project], folder: &str) -> Option<&'a Project> {
    let folder = folder.to_lowercase();
    projects
        .iter()
        .filter(|p| {
            let root = p.folder.to_lowercase();
            let separator = crate::recent::separator(&root);
            let root = root.trim_end_matches(separator);
            !root.is_empty()
                && folder
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(separator))
                || p.folder.is_empty() && folder.is_empty()
        })
        .max_by_key(|p| p.folder.len())
}

/// A worktree Dawsha made for a session reads as "shop · worktree", without the code in its folder's name.
fn named(project: Project) -> Project {
    let base = project.name.rsplit_once("-preset-").map(|(base, _)| base);
    match base.filter(|_| dawsha_workspace::is_preset_worktree(&project.folder)) {
        Some(base) if !base.is_empty() => Project {
            name: format!("{base} · worktree"),
            ..project
        },
        _ => project,
    }
}

/// The folder a session is listed under: a task of the Orchestrator belongs to its run's project, not its worktree.
fn home_of(app: &App, pane: &crate::pane::Pane) -> String {
    if let Some(run) = app.orch_run_of(pane.snapshot.session.0) {
        return run.project.clone();
    }
    let folder = folder_of(pane);
    // A finished task's session is opened again after a restart under another number, but in the same worktree.
    let slashed = folder.replace('\\', "/");
    let of = app.orch_runs().iter().find(|run| {
        let mut trees = run.tasks.iter().filter_map(|t| t.worktree.as_deref());
        trees.any(|tree| tree.replace('\\', "/").eq_ignore_ascii_case(&slashed))
    });
    of.map_or(folder, |run| run.project.clone())
}

/// The saved projects, then one for the current folder and each session's folder none of them holds.
pub fn projects(app: &App) -> Vec<Project> {
    let mut projects = app.settings.sidebar.projects.clone();
    let current = app.settings.folder.iter().cloned();
    let open = app.panes.iter().map(|pane| home_of(app, pane));
    for folder in current.chain(open) {
        if holder(&projects, &folder).is_none() {
            projects.push(named(Project::new(&folder)));
        }
    }
    projects
}

/// The open sessions in pane order.
pub fn sessions(app: &App) -> Vec<Session> {
    let projects = projects(app);
    let now = std::time::Instant::now();
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| !pane.aside)
        .map(|(i, pane)| {
            let id = pane.snapshot.session.0;
            let clock = app.sidebar.clocks.get(&id);
            Session {
                pane: i,
                id,
                title: app.shown_name(pane).into_owned(),
                project: holder(&projects, &home_of(app, pane))
                    .map(|p| p.id.clone())
                    .unwrap_or_default(),
                state: clock.map_or_else(|| pane_state(pane), |c| c.state),
                secs: clock.map_or(0, |c| now.saturating_duration_since(c.since).as_secs()),
                at: clock.map_or(unix, |c| c.at),
            }
        })
        .collect()
}

/// The project ids in the order the sidebar shows them.
pub fn displayed(app: &App) -> Vec<String> {
    let sessions = sessions(app);
    let sorted = sort_projects(&projects(app), app.settings.sidebar.sort, &sessions);
    let zones = zones(&sorted, &sessions, "", false);
    zones
        .active
        .into_iter()
        .chain(zones.pinned)
        .chain(zones.quiet)
        .map(|entry| entry.project.id)
        .collect()
}
