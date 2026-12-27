//! The window's side of the Orchestrator's inbox. It only rearranges what Dawsha already holds in memory: nothing here
//! reads the disk, runs git or asks a service for anything the Delivery page would not.

use super::{delivery, notebook_links, prefs::change_settings, App, Msg};
use crate::agent_control::rules::project_for_folder;
use crate::delivery_ui::DeliveryMsg;
use crate::inbox_items::{ago, goal_text, limited, InboxMsg, Item, Source};
use crate::inbox_store::{Added, File};
use crate::turns_state::Checks;
use dawsha_core::ids::SessionId;
use dawsha_devops::model::{PipelineStatus, PullRequest, WorkItem};
use dawsha_orchestrator::rules::key;
use dawsha_turns::checks::CheckStatus;
use iced::Task;
use std::collections::{BTreeSet, HashMap};

/// What the window holds for the inbox besides what the page draws.
#[derive(Debug, Default)]
pub struct Held {
    file: File,
    /// What agents added, oldest first.
    pub added: Vec<Added>,
    changes: u64,
    /// How many items each session added.
    pub by_session: HashMap<SessionId, u32>,
    problem: Option<String>,
    /// Whether the page has been opened, so changes are worth following.
    watching: bool,
    planned: Option<Planned>,
}

impl Held {
    /// Reads what agents added. Called once while the app starts.
    pub fn open(&mut self, path: std::path::PathBuf) {
        let (file, added, problem) = File::open(path);
        self.file = file;
        self.added = added;
        self.problem = problem;
    }
}

/// A goal handed to the start dialog whose run has not started yet.
#[derive(Debug)]
struct Planned {
    project: String,
    keys: Vec<String>,
    before: BTreeSet<String>,
}

/// Gathers the list when the page opens. The reads are the Delivery page's own, at its own pace.
pub fn collect(app: &mut App) -> Task<Msg> {
    app.inbox_held.watching = true;
    let sources = app.settings.inbox_sources;
    let wanted = sources.broken || sources.reviews || sources.stories;
    let read = if wanted {
        delivery::delivery_show(app)
    } else {
        Task::none()
    };
    rebuild(app);
    read
}

/// Something the list is made of changed.
pub(super) fn changed(app: &mut App) {
    if app.inbox_held.watching {
        rebuild(app);
    }
}

pub fn update(app: &mut App, message: InboxMsg) -> Task<Msg> {
    match message {
        InboxMsg::Pick(key) => {
            if !app.inbox.picked.remove(&key) && app.inbox.items.iter().any(|i| i.key == key) {
                app.inbox.picked.insert(key);
            }
        }
        InboxMsg::Clear => app.inbox.picked.clear(),
        InboxMsg::Plan => plan(app),
        InboxMsg::Source(source, on) => {
            change_settings(app, |s| s.inbox_sources = s.inbox_sources.with(source, on));
            return collect(app);
        }
        InboxMsg::Refresh => {
            let read = delivery::delivery_update(app, DeliveryMsg::Refresh);
            rebuild(app);
            return read;
        }
        InboxMsg::Remove(key) => {
            let next = app.inbox_held.added.iter().filter(|a| agent_key(a) != key);
            let next: Vec<Added> = next.cloned().collect();
            return keep(app, next);
        }
    }
    Task::none()
}

fn plan(app: &mut App) {
    let Some((project, _)) = app.inbox.per_project().into_iter().next() else {
        return;
    };
    let picked: Vec<&Item> = app
        .inbox
        .items
        .iter()
        .filter(|item| item.project == project && app.inbox.picked.contains(&item.key))
        .collect();
    let (goal, keys) = goal_text(&picked);
    app.inbox_held.planned = Some(Planned {
        before: runs_of(app, &project),
        project: project.clone(),
        keys,
    });
    super::factory::open_setup(app, &project, &goal);
}

fn runs_of(app: &App, project: &str) -> BTreeSet<String> {
    let wanted = key(project);
    app.orchestrator
        .runs
        .iter()
        .filter(|run| key(&run.project) == wanted)
        .map(|run| run.id.clone())
        .collect()
}

/// Unticks the planned items once their run has really started.
pub(super) fn settle(app: &mut App) {
    let Some(planned) = &app.inbox_held.planned else {
        return;
    };
    if runs_of(app, &planned.project).is_subset(&planned.before) {
        return;
    }
    for key in app
        .inbox_held
        .planned
        .take()
        .into_iter()
        .flat_map(|p| p.keys)
    {
        app.inbox.picked.remove(&key);
    }
}

/// Takes `next` as what agents added and writes it off the window's thread.
pub(super) fn keep(app: &mut App, next: Vec<Added>) -> Task<Msg> {
    app.inbox_held.added = next;
    app.inbox_held.changes += 1;
    changed(app);
    let (file, change) = (app.inbox_held.file.clone(), app.inbox_held.changes);
    let items = app.inbox_held.added.clone();
    crate::work::perform(async move { file.write(change, items) }, Msg::InboxSaved)
}

fn rebuild(app: &mut App) {
    let items = gather(app);
    let loading = app.delivery.loading || app.team_board.loading;
    let mut problems = Vec::new();
    if app.delivery.error.is_some() || app.team_board.error.is_some() {
        let why = "Some pull requests or stories could not be read. Delivery says why.";
        problems.push((Source::Review, why.to_owned()));
    }
    if let Some(why) = &app.inbox_held.problem {
        problems.push((Source::Agent, why.clone()));
    }
    if !loading {
        app.inbox
            .picked
            .retain(|key| items.iter().any(|item| item.key == *key));
    }
    app.inbox.items = items;
    app.inbox.loading = loading;
    app.inbox.problems = problems;
}

/// The added project on this PC that holds `folder`.
pub(super) fn added_project(projects: &[String], folder: &str) -> Option<String> {
    project_for_folder(projects, folder)
        .filter(|found| dawsha_core::local_path::is_local(std::path::Path::new(found)))
        .map(str::to_owned)
}

/// Everything there is to work on, in the order of the sources.
pub(super) fn gather(app: &App) -> Vec<Item> {
    let projects = app.settings.project_folders();
    let sources = app.settings.inbox_sources;
    let mut items = Vec::new();
    if sources.broken {
        failed_checks(app, &projects, &mut items);
    }
    for board in boards(app) {
        let Some(project) = added_project(&projects, &board.folder) else {
            continue;
        };
        items.extend(board.prs.iter().flat_map(|pr| pull_items(&project, pr)));
        items.extend(board.items.iter().filter_map(|item| story(&project, item)));
    }
    if sources.notes {
        notes(app, &projects, &mut items);
    }
    items.extend(from_agents(app, &projects));
    items.retain(|item| sources.on(item.source));
    limited(items)
}

/// What the Delivery and Board pages last read. Only the person's own work items.
fn boards(app: &App) -> impl Iterator<Item = crate::team_board_ui::BoardProject> + '_ {
    let delivery = app.delivery.projects.iter().cloned();
    let team = app.team_board.data.iter().flat_map(|data| &data.projects);
    delivery.chain(team.cloned().map(|mut board| {
        board.items.retain(|item| item.mine == Some(true));
        board
    }))
}

fn pull_items(project: &str, pr: &PullRequest) -> Vec<Item> {
    let item = |source: Source, kind: &str, title: String, detail: String| Item {
        key: format!("{kind}:{}:{}", key(project), pr.id),
        source,
        title,
        project: project.to_owned(),
        place: Some(format!("pull request {}", pr.id)),
        when: "open".to_owned(),
        detail,
    };
    let mut found = Vec::new();
    if pr.is_mine && pr.pipeline == PipelineStatus::Failed {
        let title = format!("Build failed: {}", pr.title);
        let detail = format!("Branch {} into {}.", pr.branch, pr.target);
        found.push(item(Source::Broken, "build", title, detail));
    }
    if pr.unread_since_mine > 0 && !pr.last_comment_by_me {
        let detail = format!(
            "{} new comments on branch {}. Read them in the pull request.",
            pr.unread_since_mine, pr.branch
        );
        found.push(item(Source::Review, "review", pr.title.clone(), detail));
    }
    found
}

fn story(project: &str, work: &WorkItem) -> Option<Item> {
    let ended = ["closed", "done", "resolved", "removed", "completed"];
    if work.mine == Some(false) || ended.contains(&work.state.to_lowercase().as_str()) {
        return None;
    }
    let when = match work.iteration {
        Some(_) => "this sprint".to_owned(),
        None => "open".to_owned(),
    };
    let detail = match work.criteria.trim() {
        "" => work.description.clone(),
        criteria => format!("{}\n{criteria}", work.description),
    };
    Some(Item {
        key: format!("story:{}:{}", key(project), work.id),
        source: Source::Story,
        title: work.title.clone(),
        project: project.to_owned(),
        place: Some(format!("story {}", work.id)),
        when,
        detail,
    })
}

/// The checks that failed in the sessions that are open. A run looks after its own.
fn failed_checks(app: &App, projects: &[String], items: &mut Vec<Item>) {
    for (session, card) in &app.turns.latest_checks {
        if app.orchestrator.run_of(*session).is_some() {
            continue;
        }
        let checks = app.turns.cards.get(card).and_then(|c| c.checks.as_ref());
        let folder = notebook_links::pane_project(app, *session);
        let project = folder.and_then(|folder| added_project(projects, &folder));
        let (Some(Checks { results, .. }), Some(project)) = (checks, project) else {
            continue;
        };
        let failed = results.iter().filter(|r| r.status == CheckStatus::Failed);
        items.extend(failed.map(|result| Item {
            key: format!("check:{}:{}", key(&project), result.command_id),
            source: Source::Broken,
            title: format!("{} failed", result.display),
            project: project.clone(),
            place: Some("check".to_owned()),
            when: "last run".to_owned(),
            detail: result.excerpt.clone(),
        }));
    }
    items.sort_by(|a, b| a.key.cmp(&b.key));
}

/// The person's open tasks and notes of a project. What they keep from agents stays out.
fn notes(app: &App, projects: &[String], items: &mut Vec<Item>) {
    let now = crate::services::now_millis();
    let open = app.settings.home_todos.iter();
    for todo in open.filter(|t| !t.hidden && (t.note || !t.done)) {
        let folder = todo.project.as_deref();
        let Some(project) = folder.and_then(|folder| added_project(projects, folder)) else {
            continue;
        };
        items.push(Item {
            key: format!("note:{}", todo.id),
            source: Source::Note,
            title: todo.text.clone(),
            project,
            place: Some(if todo.note { "note" } else { "task" }.to_owned()),
            when: ago(todo.changed_at.max(todo.created_at), now),
            detail: todo.body.clone(),
        });
    }
}

fn agent_key(added: &Added) -> String {
    format!("agent:{}", added.id)
}

/// Newest first.
fn from_agents<'a>(app: &'a App, projects: &'a [String]) -> impl Iterator<Item = Item> + 'a {
    let now = crate::services::now_millis();
    app.inbox_held.added.iter().rev().filter_map(move |added| {
        Some(Item {
            key: agent_key(added),
            source: Source::Agent,
            title: added.title.clone(),
            project: added_project(projects, &added.project)?,
            place: added.draft.then(|| "waiting draft".to_owned()),
            when: ago(added.at, now),
            detail: added.detail.clone(),
        })
    })
}

#[cfg(test)]
mod tests;
