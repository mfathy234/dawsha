//! What a link of a note or task points at now: its name, its agent's mark and the message that opens it.

use super::{App, Msg};
use crate::home_todos::HomeTodo;
use crate::notebook::{Link, Linked};
use crate::pane::{Kind, Pane};
use dawsha_core::ids::SessionId;

/// A thing an item is or can be linked to.
#[derive(Debug, Clone)]
pub struct Target {
    pub link: Linked,
    pub kind: Option<Kind>,
    /// Opens it; None when it is gone.
    pub open: Option<Msg>,
}

/// The folder of the project a pane works in: the added project that holds it, else its own folder.
pub(crate) fn pane_project(app: &App, session: SessionId) -> Option<String> {
    let folder = pane_folder(app, session)?;
    let projects = app.settings.project_folders();
    crate::agent_control::rules::project_for_folder(&projects, &folder)
        .map(str::to_string)
        .or(Some(folder))
}

/// The folder a pane works in, a worktree Dawsha made counting as its project. A folder above it never counts, so this
/// is what a permission to read a database is kept for.
pub(crate) fn pane_folder(app: &App, session: SessionId) -> Option<String> {
    let pane = app.panes.iter().find(|p| p.snapshot.session == session)?;
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.as_str())
        .or(pane.folder.as_deref())?;
    // A worktree Dawsha made stands beside its project and does not last; what is written there is the project's.
    let folder = match folder.rsplit_once("-preset-") {
        Some((project, _)) if dawsha_workspace::is_preset_worktree(folder) => project,
        _ => folder,
    };
    crate::recent::clean(folder)
}

/// What a session without a conversation yet is called in a link.
fn pane_key(pane: &Pane) -> String {
    let started = pane.launch.as_ref().map_or(0, |launch| launch.started_at);
    format!("pane:{}:{started}", pane.snapshot.session.0)
}

/// The place of the pane a session link names.
pub fn pane_of(app: &App, id: &str) -> Option<usize> {
    app.panes
        .iter()
        .position(|pane| pane.agent_session.as_deref() == Some(id) || pane_key(pane) == id)
}

/// The link an item gets for the pane at `index`; shells have none.
pub fn session_link(app: &App, index: usize) -> Option<Linked> {
    let pane = app.panes.get(index)?;
    let agent = pane.kind.agent()?;
    Some(Linked {
        to: Link::Session {
            id: pane.agent_session.clone().unwrap_or_else(|| pane_key(pane)),
        },
        name: pane.name.clone(),
        agent: agent.to_string(),
    })
}

pub(crate) fn kind_of(agent: &str) -> Option<Kind> {
    [Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .find(|kind| kind.agent() == Some(agent))
}

/// A task of the Orchestrator: its title, its agent's mark, and its page.
fn resolve_task(app: &App, run: &str, task: &str) -> Option<Target> {
    let run = app.orch_run(run)?;
    run.task(task).map(|task| task_target(&run.id, task))
}

/// The tasks of the open runs, which an item can be linked to.
fn task_targets(app: &App) -> Vec<Target> {
    app.orch_runs()
        .iter()
        .filter(|run| run.is_open())
        .flat_map(|run| run.tasks.iter().map(|task| task_target(&run.id, task)))
        .collect()
}

fn task_target(run: &str, task: &dawsha_orchestrator::Task) -> Target {
    let agent = task.agent.kind.clone();
    Target {
        kind: kind_of(&agent),
        open: Some(Msg::OrchUi(crate::orch::OrchUiMsg::OpenTask(
            run.to_owned(),
            task.id.clone(),
        ))),
        link: Linked {
            to: Link::Task {
                run: run.to_owned(),
                task: task.id.clone(),
            },
            name: task.title.clone(),
            agent,
        },
    }
}

/// What `link` is now; a gone one keeps the name it was last seen with.
pub fn resolve(app: &App, link: &Linked) -> Target {
    let found = match &link.to {
        Link::Session { id } => pane_of(app, id).map(|index| Target {
            link: Linked {
                name: app.panes[index].name.clone(),
                ..link.clone()
            },
            kind: Some(app.panes[index].kind),
            open: Some(Msg::HomeOpen(index)),
        }),
        Link::Task { run, task } => resolve_task(app, run, task),
    };
    found.unwrap_or_else(|| Target {
        link: link.clone(),
        kind: kind_of(&link.agent),
        open: None,
    })
}

/// Everything an item can be linked to now: the open agent sessions, then the orchestrator's tasks.
pub fn targets(app: &App) -> Vec<Target> {
    (0..app.panes.len())
        .filter(|&index| !app.panes[index].ended())
        .filter_map(|index| {
            session_link(app, index).map(|link| Target {
                kind: Some(app.panes[index].kind),
                open: Some(Msg::HomeOpen(index)),
                link,
            })
        })
        .chain(task_targets(app))
        .collect()
}

/// Whether the item is linked to the pane at `index`.
pub fn links_pane(app: &App, item: &HomeTodo, index: usize) -> bool {
    item.links.iter().any(|link| match &link.to {
        Link::Session { id } => pane_of(app, id) == Some(index),
        Link::Task { run, task } => app.orch_session(run, Some(task)).is_some_and(|id| {
            app.panes
                .get(index)
                .is_some_and(|p| p.snapshot.session.0 == id)
        }),
    })
}

/// The list with each link to an open session brought up to date: its name, and its conversation once it has one.
pub(super) fn refreshed(app: &App, items: &[HomeTodo]) -> Vec<HomeTodo> {
    items
        .iter()
        .map(|item| HomeTodo {
            links: item
                .links
                .iter()
                .map(|link| match &link.to {
                    Link::Session { id } => pane_of(app, id)
                        .and_then(|index| session_link(app, index))
                        .unwrap_or_else(|| link.clone()),
                    Link::Task { .. } => link.clone(),
                })
                .collect(),
            ..item.clone()
        })
        .collect()
}
