//! The Scheduled page's messages: the two lists, their forms and questions.

mod run;

use super::{App, Msg};
use crate::automation::form::{self, Form};
use crate::automation::saved::{Agent, Automation, Task as QueuedTask, TaskState};
use crate::automation::{clean_prompt, title_of, PROMPT_MAX};
use chrono::Local;
use iced::widget::text_editor::{Action, Content};
use iced::Task;

pub use run::{pane_of, tick, State};

/// The schedule being added or edited.
pub struct ScheduleDraft {
    /// The fields; the prompt is kept in `prompt` until it is saved.
    pub form: Form,
    /// The schedule being edited, or None for a new one.
    pub editing: Option<String>,
    pub prompt: Content,
    pub error: Option<String>,
}

/// The prompt being added to a project's queue.
pub struct TaskDraft {
    pub project: String,
    pub agent: Agent,
    pub prompt: Content,
    pub error: Option<String>,
}

/// What is being asked before it is lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Schedule(String),
    Task(String),
}

#[derive(Debug, Clone)]
pub enum AutomationMsg {
    /// The Work page shows this view instead of its own.
    Show(bool),
    Add,
    Edit(String),
    Name(String),
    Project(String),
    Agent(String),
    Prompt(Action),
    Kind(String),
    Day(u8, bool),
    Time(String),
    Date(String),
    Worktree(bool),
    Save,
    Toggle(String, bool),
    RunNow(String),
    AskDelete(String),
    QueueProject(String),
    AddTask,
    TaskPrompt(Action),
    TaskAgent(String),
    SaveTask,
    Move(String, bool),
    Retry(String),
    AskRemove(String),
    Start(String),
    Stop(String),
    QueueAgent(String),
    Parallel(String),
    Confirm,
    /// Closes the open form or question without changing anything.
    Dismiss,
    OpenPane(String),
    /// The folder of a start was checked and its worktree made.
    Prepared(u64, Result<String, String>),
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn new_id() -> String {
    let nanos = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    format!("n{nanos:x}")
}

/// Saves a change and only then keeps it, so nothing is acted on that the file does not say.
fn commit(app: &mut App, change: impl FnOnce(&mut Automation)) -> Result<(), String> {
    let mut next = app.settings.clone();
    change(&mut next.automation);
    if next == app.settings {
        return Ok(());
    }
    if let Some(path) = app.settings_file.as_deref() {
        super::prefs::save_settings(path, &next).map_err(|error| error.to_string())?;
    }
    app.settings = next;
    Ok(())
}

/// [`commit`] for a change made by the person: a failure is said in the window.
fn keep(app: &mut App, change: impl FnOnce(&mut Automation)) -> bool {
    match commit(app, change) {
        Ok(()) => true,
        Err(error) => {
            app.status = format!("Could not save settings: {error}");
            false
        }
    }
}

fn first_project(app: &App) -> Option<String> {
    app.settings.sidebar.projects.first().map(|p| p.id.clone())
}

/// The project whose queue is shown.
pub fn queue_project(app: &App) -> Option<String> {
    let projects = &app.settings.sidebar.projects;
    app.automation
        .queue_project
        .as_ref()
        .filter(|id| projects.iter().any(|p| &p.id == *id))
        .cloned()
        .or_else(|| first_project(app))
}

fn blank(project: String) -> Form {
    let in_an_hour = Local::now() + chrono::Duration::hours(1);
    Form {
        name: String::new(),
        project,
        agent: Agent::Claude,
        prompt: String::new(),
        once: false,
        days: vec![1, 2, 3, 4, 5],
        time: "09:00".into(),
        date: in_an_hour.format("%Y-%m-%d %H:%M").to_string(),
        worktree: true,
    }
}

fn edit_draft(app: &App, id: &str) -> Option<ScheduleDraft> {
    let schedule = app.settings.automation.schedule(id)?;
    let mut form = blank(schedule.project.clone());
    form.name.clone_from(&schedule.name);
    form.agent = schedule.agent;
    form.worktree = schedule.worktree;
    match schedule
        .once_at
        .and_then(chrono::DateTime::from_timestamp_millis)
    {
        Some(at) => {
            form.once = true;
            form.date = at
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string();
        }
        None => {
            form.days.clone_from(&schedule.days);
            form.time = format!("{:02}:{:02}", schedule.hour, schedule.minute);
        }
    }
    Some(ScheduleDraft {
        prompt: Content::with_text(&schedule.prompt),
        form,
        editing: Some(schedule.id.clone()),
        error: None,
    })
}

fn save_schedule(app: &mut App) {
    let Some(mut draft) = app.automation.form.take() else {
        return;
    };
    draft.form.prompt = draft.prompt.text();
    let existing = draft
        .editing
        .as_deref()
        .and_then(|id| app.settings.automation.schedule(id));
    let id = draft.editing.clone().unwrap_or_else(new_id);
    match form::build(&draft.form, id, existing, now_ms(), &Local) {
        Ok(schedule) => {
            if !keep(app, |a| a.put_schedule(schedule)) {
                draft.error = Some("The schedule could not be saved.".into());
                app.automation.form = Some(draft);
            }
        }
        Err(error) => {
            draft.error = Some(error.to_string());
            app.automation.form = Some(draft);
        }
    }
}

fn save_task(app: &mut App) {
    let Some(mut draft) = app.automation.add.take() else {
        return;
    };
    let prompt = clean_prompt(&draft.prompt.text());
    let error = if prompt.is_empty() {
        Some("Enter the prompt for this task.")
    } else if prompt.chars().count() > PROMPT_MAX {
        Some("The prompt is longer than 8000 characters.")
    } else {
        let task = QueuedTask {
            id: new_id(),
            project: draft.project.clone(),
            name: title_of(&prompt, 60),
            prompt,
            agent: Some(draft.agent),
            state: TaskState::Queued,
            pane: None,
            error: None,
            created_at: now_ms(),
            extra: Default::default(),
        };
        (!keep(app, |a| a.push_task(task))).then_some("The task could not be saved.")
    };
    if let Some(error) = error {
        draft.error = Some(error.into());
        app.automation.add = Some(draft);
    }
}

fn confirm(app: &mut App) {
    match app.automation.ask.take() {
        Some(Ask::Schedule(id)) => {
            if keep(app, |a| a.remove_schedule(&id)) {
                app.automation.forget_schedule(&id);
            }
        }
        Some(Ask::Task(id)) => {
            let running = app
                .settings
                .automation
                .task(&id)
                .is_some_and(|t| t.state == TaskState::Running);
            if !running {
                keep(app, |a| a.remove_task(&id));
            }
        }
        None => {}
    }
}

impl App {
    /// Whether a form or question of the Scheduled page covers the window.
    pub fn automation_dialog_open(&self) -> bool {
        let held = &self.automation;
        held.form.is_some() || held.add.is_some() || held.ask.is_some()
    }
}

pub(super) fn update(app: &mut App, message: AutomationMsg) -> Task<Msg> {
    use AutomationMsg as M;
    match message {
        M::Show(on) => app.automation.on_work = on,
        M::Add => {
            app.automation.form = first_project(app).map(|project| ScheduleDraft {
                form: blank(project),
                editing: None,
                prompt: Content::new(),
                error: None,
            });
        }
        M::Edit(id) => app.automation.form = edit_draft(app, &id),
        M::Name(value) => draft(app, |d| d.form.name = value.chars().take(120).collect()),
        M::Project(value) => draft(app, |d| d.form.project = value),
        M::Agent(value) => draft(app, |d| {
            d.form.agent = Agent::from_id(&value).unwrap_or_default()
        }),
        M::Prompt(action) => draft(app, |d| d.prompt.perform(action)),
        M::Kind(value) => draft(app, |d| d.form.once = value == "once"),
        M::Day(day, on) => draft(app, |d| {
            d.form.days.retain(|held| *held != day);
            if on {
                d.form.days.push(day);
            }
        }),
        M::Time(value) => draft(app, |d| d.form.time = value),
        M::Date(value) => draft(app, |d| d.form.date = value),
        M::Worktree(on) => draft(app, |d| d.form.worktree = on),
        M::Save => save_schedule(app),
        M::Toggle(id, on) => {
            let now = now_ms();
            keep(app, |a| {
                if let Some(s) = a.schedules_mut().find(|s| s.id == id) {
                    s.enabled = on;
                    // Turning a schedule on never starts what it missed while it was off.
                    s.last_checked_at = Some(now);
                }
            });
        }
        M::RunNow(id) => return run::run_now(app, &id, now_ms()),
        M::AskDelete(id) => app.automation.ask = Some(Ask::Schedule(id)),
        M::QueueProject(id) => app.automation.queue_project = Some(id),
        M::AddTask => {
            let agent = app.settings.automation.agent;
            app.automation.add = queue_project(app).map(|project| TaskDraft {
                project,
                agent,
                prompt: Content::new(),
                error: None,
            });
        }
        M::TaskPrompt(action) => {
            if let Some(d) = app.automation.add.as_mut() {
                d.prompt.perform(action);
            }
        }
        M::TaskAgent(value) => {
            if let Some(d) = app.automation.add.as_mut() {
                d.agent = Agent::from_id(&value).unwrap_or_default();
            }
        }
        M::SaveTask => save_task(app),
        M::Move(id, up) => {
            keep(app, |a| a.move_task(&id, up));
        }
        M::Retry(id) => {
            keep(app, |a| {
                if let Some(t) = a.task_mut(&id).filter(|t| t.state == TaskState::Failed) {
                    t.state = TaskState::Queued;
                    t.pane = None;
                    t.error = None;
                }
            });
        }
        M::AskRemove(id) => app.automation.ask = Some(Ask::Task(id)),
        M::Start(project) => return run::start_queue(app, project),
        M::Stop(project) => {
            app.automation.active.remove(&project);
        }
        M::QueueAgent(value) => {
            keep(app, |a| {
                a.agent = Agent::from_id(&value).unwrap_or_default()
            });
        }
        M::Parallel(value) => {
            if let Ok(count) = value.parse::<u32>() {
                keep(app, |a| a.concurrency = count.clamp(1, 10));
            }
        }
        M::Confirm => confirm(app),
        M::Dismiss => {
            app.automation.form = None;
            app.automation.add = None;
            app.automation.ask = None;
        }
        M::OpenPane(key) => {
            if let Some(at) = pane_of(app, &key) {
                let show = super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show));
                return Task::batch([show, super::update(app, Msg::Focus(at))]);
            }
        }
        M::Prepared(request, result) => run::prepared(app, request, result),
    }
    Task::none()
}

fn draft(app: &mut App, change: impl FnOnce(&mut ScheduleDraft)) {
    if let Some(draft) = app.automation.form.as_mut() {
        change(draft);
        draft.error = None;
    }
}

pub(super) fn spawned(app: &mut App, request: u64, session: Option<dawsha_core::ids::SessionId>) {
    run::spawned(app, request, session);
}
