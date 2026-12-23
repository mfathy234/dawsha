//! The Tasks tab: a project's tasks, their goal, linked sessions and history. Tasks are saved with the settings.

use super::PageMsg;
use crate::app::resume::ResumeEntry;
use crate::app::{change_settings, App, Msg};
use crate::project_tasks::Task as Saved;
use crate::services::now_millis;
use dawsha_agents::scan;
use dawsha_core::local_path::is_local;
use iced::widget::text_editor;
use iced::Task;
use std::path::Path;

const LISTED: usize = 30;

/// What the small name-or-text dialog is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Name,
    Rename,
    Note,
    Commit,
}

/// A message of the Tasks tab.
#[derive(Debug, Clone)]
pub enum TasksMsg {
    Project(String),
    Select(String),
    Ask(Ask),
    Text(String),
    Confirm,
    Cancel,
    AskDelete,
    Delete,
    Goal(text_editor::Action),
    /// The saved sessions of a project finished listing.
    Sessions(String, Vec<ResumeEntry>),
    Choose(String),
    Link,
    Unlink(String),
    Resume(String),
    RemoveEvent(String),
}

/// What the Tasks tab has open.
#[derive(Default)]
pub struct TasksState {
    pub project: Option<String>,
    pub task: Option<String>,
    pub goal: text_editor::Content,
    /// The open dialog and what is typed in it.
    pub asking: Option<(Ask, String)>,
    /// The task whose delete question is open.
    pub deleting: Option<String>,
    pub sessions: Vec<ResumeEntry>,
    pub choice: Option<String>,
}

/// The `claude:<id>` form a task links a session by.
pub fn session_key(entry: &ResumeEntry) -> Option<String> {
    let agent = match entry.session.agent {
        scan::Agent::Claude => "claude",
        scan::Agent::Codex => "codex",
        scan::Agent::Agy => return None,
    };
    Some(format!("{agent}:{}", entry.session.id))
}

/// The open task, when it belongs to the open project.
pub fn current(app: &App) -> Option<&Saved> {
    let state = &app.pages.tasks;
    app.settings.tasks.iter().find(|task| {
        Some(&task.id) == state.task.as_ref() && Some(&task.project_id) == state.project.as_ref()
    })
}

fn list_sessions(folder: String) -> Vec<ResumeEntry> {
    if !is_local(Path::new(&folder)) {
        return Vec::new();
    }
    let mut sessions = Vec::new();
    if let Some(dir) = scan::claude_projects_dir() {
        sessions.extend(scan::claude_sessions(&dir, &folder, LISTED));
    }
    if let Some(home) = scan::codex_home() {
        sessions.extend(scan::codex_sessions(&home, &folder, LISTED));
    }
    sessions.sort_by_key(|session| std::cmp::Reverse(session.modified));
    sessions
        .into_iter()
        .map(|session| ResumeEntry {
            folder: folder.clone(),
            session,
        })
        .collect()
}

/// Picks a project and a task to show and lists the project's saved sessions.
pub(super) fn show(app: &mut App) -> Task<Msg> {
    let projects = crate::app::sidebar::projects(app);
    let state = &app.pages.tasks;
    let project = projects
        .iter()
        .find(|p| Some(&p.id) == state.project.as_ref())
        .or_else(|| projects.first())
        .cloned();
    let Some(project) = project else {
        app.pages.tasks = TasksState::default();
        return Task::none();
    };
    app.pages.tasks.project = Some(project.id.clone());
    let first = current(app).map(|t| t.id.clone()).or_else(|| {
        app.settings
            .tasks
            .iter()
            .find(|t| t.project_id == project.id)
            .map(|t| t.id.clone())
    });
    open(app, first);
    let (id, folder) = (project.id, project.folder);
    crate::work::perform(async move { list_sessions(folder) }, move |found| {
        Msg::Page(PageMsg::Tasks(TasksMsg::Sessions(id.clone(), found)))
    })
}

fn open(app: &mut App, id: Option<String>) {
    app.pages.tasks.task = id;
    let note = current(app).map(|t| t.note.clone()).unwrap_or_default();
    app.pages.tasks.goal = text_editor::Content::with_text(&note);
    app.pages.tasks.choice = None;
}

fn change(app: &mut App, edit: impl FnOnce(&Saved) -> Saved) {
    let Some(task) = current(app) else {
        return;
    };
    let next = edit(task);
    if next == *task {
        return;
    }
    change_settings(app, |settings| {
        if let Some(found) = settings.tasks.iter_mut().find(|t| t.id == next.id) {
            *found = next;
        }
    });
}

fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    format!(
        "{prefix}-{}-{}",
        now_millis(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    )
}

fn confirm(app: &mut App) {
    let Some((ask, text)) = app.pages.tasks.asking.clone() else {
        return;
    };
    if text.trim().is_empty() {
        return;
    }
    app.pages.tasks.asking = None;
    let now = now_millis();
    match ask {
        Ask::Name => {
            let Some(project) = app.pages.tasks.project.clone() else {
                return;
            };
            let Some(task) = Saved::new(new_id("task"), &project, &text, now) else {
                return;
            };
            let id = task.id.clone();
            change_settings(app, |settings| settings.tasks.push(task));
            open(app, Some(id));
        }
        Ask::Rename => change(app, |task| Saved {
            title: text.trim().chars().take(160).collect(),
            ..task.clone()
        }),
        Ask::Note | Ask::Commit => change(app, |task| {
            task.with_event(new_id("event"), ask == Ask::Commit, &text, now)
        }),
    }
}

pub(super) fn update(app: &mut App, message: TasksMsg) -> Task<Msg> {
    match message {
        TasksMsg::Project(id) => {
            app.pages.tasks = TasksState {
                project: Some(id),
                ..TasksState::default()
            };
            return show(app);
        }
        TasksMsg::Select(id) => open(app, Some(id)),
        TasksMsg::Ask(ask) => {
            let text = match ask {
                Ask::Rename => current(app).map(|t| t.title.clone()).unwrap_or_default(),
                _ => String::new(),
            };
            app.pages.tasks.asking = Some((ask, text));
        }
        TasksMsg::Text(text) => {
            if let Some(asking) = app.pages.tasks.asking.as_mut() {
                asking.1 = text;
            }
        }
        TasksMsg::Confirm => confirm(app),
        TasksMsg::Cancel => {
            app.pages.tasks.asking = None;
            app.pages.tasks.deleting = None;
        }
        TasksMsg::AskDelete => app.pages.tasks.deleting = current(app).map(|t| t.id.clone()),
        TasksMsg::Delete => {
            if let Some(id) = app.pages.tasks.deleting.take() {
                change_settings(app, |settings| settings.tasks.retain(|t| t.id != id));
                return show(app);
            }
        }
        TasksMsg::Goal(action) => {
            let edits = action.is_edit();
            app.pages.tasks.goal.perform(action);
            if edits {
                let note = app.pages.tasks.goal.text();
                change(app, |task| task.with_note(note.trim_end()));
            }
        }
        TasksMsg::Sessions(project, sessions) => {
            if app.pages.tasks.project.as_ref() == Some(&project) {
                app.pages.tasks.sessions = sessions;
            }
        }
        TasksMsg::Choose(key) => app.pages.tasks.choice = Some(key),
        TasksMsg::Link => {
            if let Some(key) = app.pages.tasks.choice.take() {
                change(app, |task| task.linked(&key));
            }
        }
        TasksMsg::Unlink(key) => change(app, |task| task.unlinked(&key)),
        TasksMsg::Resume(key) => {
            let entry = app
                .pages
                .tasks
                .sessions
                .iter()
                .find(|entry| session_key(entry).as_ref() == Some(&key))
                .cloned();
            if let Some(entry) = entry {
                return super::super::update(app, Msg::Resume(entry));
            }
        }
        TasksMsg::RemoveEvent(id) => change(app, |task| task.without_event(&id)),
    }
    Task::none()
}
