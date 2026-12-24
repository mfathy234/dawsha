//! The New mission form's messages: the six steps, the imports, reading the repositories and saving the draft. File, process
//! and network work runs off the window's thread; the form ignores edits while a save or an import runs.

use super::missions::{missions_read, select_mission};
use super::{App, Msg};
use crate::missions_ui::document::read_document;
use crate::missions_ui::gate::{self, Ask};
use crate::missions_ui::service::{missions_dir, save_plan};
use crate::missions_ui::steps::{self, append_source};
use crate::missions_ui::wizard::{ImportMode, Inspected, WizardState};
use crate::missions_ui::{Editors, Engine};
use dawsha_devops::model::WorkItem;
use dawsha_missions::planning::{screen_text, source_text};
use dawsha_missions::Autonomy;
use iced::widget::{operation, scrollable::AbsoluteOffset, text_editor};
use iced::Task;

/// The scroll area of the form's body.
pub const BODY: &str = "mission-wizard-body";
const NO_ISSUE: &str = "Select a project and enter an issue number.";

/// What the form's controls send, besides the messages the window already has.
#[derive(Debug, Clone)]
pub enum WizardMsg {
    /// Go to a step already passed.
    Step(usize),
    /// The step's own button, on the steps that only check and move on.
    Next,
    Mode(String),
    ChooseDocument,
    /// The picked documents: their names and joined text, or none when the dialog was closed.
    Document(u64, Result<Option<(String, String)>, String>),
    IssueProject(String),
    IssueNumber(String),
    ImportIssue,
    IssueRead(u64, String, u64, Box<Result<WorkItem, String>>),
    ShowPrior,
    Filter(String),
    Constraints(text_editor::Action),
    Name(String),
    Task(usize),
    AddTask,
    RemoveTask,
    Title(text_editor::Action),
    Milestone(String),
    TaskRepo(String),
    Paths(text_editor::Action),
    Tests(text_editor::Action),
    Verify(String),
    Needs(String),
    Minutes(String),
    Quota(String),
    Worker(String),
    Parallel(String),
    Reserve(String),
    Retries(String),
    Autonomy(String),
    Switching(bool),
}

/// Opens a blank form. A form that is already open is left as it is.
pub(super) fn open(app: &mut App) {
    if app.missions.wizard.is_some() {
        return;
    }
    app.missions.editors = Editors::default();
    app.missions.wizard = Some(WizardState::new(&app.settings.recent_folders));
}

/// Opens the form on the selected mission to replan it.
pub(super) fn edit_plan(app: &mut App) {
    let Some(m) = app.missions.current() else {
        return;
    };
    if m.status == "running" || m.tasks.iter().any(|t| t.active) {
        return;
    }
    let state = WizardState::edit(m, &app.settings.recent_folders);
    app.missions.editors = Editors {
        constraints: text_editor::Content::with_text(&state.plan.constraints),
        ..Editors::default()
    };
    app.missions.wizard = Some(state);
}

fn close(app: &mut App) {
    app.missions.wizard = None;
    app.missions.editors = Editors::default();
}

/// Closes the form, asking first when it holds work that would be lost.
pub(super) fn cancel(app: &mut App) {
    let Some(state) = app.missions.wizard.as_ref().filter(|s| !s.saving) else {
        return;
    };
    if !state.has_work() {
        close(app);
        return;
    }
    let title = state.plan.title.trim();
    let name = if title.is_empty() {
        "this new mission"
    } else {
        title
    };
    let ask: Ask = gate::discard_ask(name, state.editing.is_some());
    gate::open(&mut app.missions.ask, ask);
}

/// The person agreed to drop the form.
pub(super) fn discard(app: &mut App) {
    close(app);
}

/// The person agreed to take a task out of the plan.
pub(super) fn remove_task(app: &mut App, id: &str) {
    let Some(state) = app.missions.wizard.as_mut().filter(|s| !s.pending()) else {
        return;
    };
    let Some(at) = state.plan.tasks.iter().position(|t| t.id == id) else {
        return;
    };
    state.plan.tasks.remove(at);
    state.task = at.min(state.plan.tasks.len().saturating_sub(1));
    load_task(app);
}

/// The form, while its fields take edits. An analysis that is running no longer describes it and is dropped.
fn editable(app: &mut App) -> Option<&mut WizardState> {
    let state = app
        .missions
        .wizard
        .as_mut()
        .filter(|s| !s.saving && !s.importing)?;
    state.analyzing = false;
    Some(state)
}

fn edit(app: &mut App, change: impl FnOnce(&mut WizardState)) {
    if let Some(state) = editable(app) {
        change(state);
    }
}

fn fail(app: &mut App, error: String) {
    if let Some(state) = app.missions.wizard.as_mut() {
        state.error = Some(error);
    }
}

fn load_task(app: &mut App) {
    let Some(state) = app.missions.wizard.as_mut() else {
        return;
    };
    let Some(task) = state.plan.tasks.get(state.task) else {
        return;
    };
    let editors = &mut app.missions.editors;
    editors.title = text_editor::Content::with_text(&task.title);
    editors.paths = text_editor::Content::with_text(&task.paths.join("\n"));
    editors.tests = text_editor::Content::with_text(&task.tests.join("\n"));
    state.needs_text = task.needs.join(", ");
}

/// Shows a step from its top, with the editors filled from the plan.
fn go(app: &mut App, step: usize) -> Task<Msg> {
    let Some(state) = app.missions.wizard.as_mut() else {
        return Task::none();
    };
    let moved = state.step != step;
    state.step = step;
    state.error = None;
    state.analyzing = false;
    app.missions.editors.constraints = text_editor::Content::with_text(&state.plan.constraints);
    load_task(app);
    if moved {
        operation::scroll_to(BODY, AbsoluteOffset { x: 0.0, y: 0.0 })
    } else {
        Task::none()
    }
}

/// An edit of one of the form's editors: the new text, or none when only the cursor moved.
fn typed(content: &mut text_editor::Content, action: text_editor::Action) -> Option<String> {
    let changes = action.is_edit();
    content.perform(action);
    changes.then(|| content.text().trim_end_matches('\n').to_string())
}

/// Applies an edit to the goal or plan.
pub(super) fn edit_source(app: &mut App, action: text_editor::Action) {
    if editable(app).is_none() {
        return;
    }
    if let Some(text) = typed(&mut app.missions.editors.source, action) {
        edit(app, |state| {
            state.imported.clear();
            state.set_source(text);
        });
    }
}

/// Chooses a repository, or takes it out of the choice.
pub(super) fn toggle_repository(app: &mut App, folder: String) {
    edit(app, |state| {
        match state.selected.iter().position(|f| f == &folder) {
            Some(at) => {
                state.selected.remove(at);
            }
            None => state.selected.push(folder),
        }
    });
}

fn put_source(app: &mut App, imported: String, text: &str) -> Result<(), String> {
    let Some(state) = app.missions.wizard.as_mut() else {
        return Ok(());
    };
    let joined = append_source(&state.source, text)?;
    state.imported = imported;
    state.error = None;
    app.missions.editors.source = text_editor::Content::with_text(&joined);
    state.set_source(joined);
    Ok(())
}

/// Adds a saved mission's unfinished tasks to the text; the saved mission is not changed.
pub(super) fn load_saved_mission(app: &mut App, id: &str) {
    if editable(app).is_none() {
        return;
    }
    let Some(mission) = app.missions.missions.iter().find(|m| m.id == id) else {
        return;
    };
    let title = mission.plan.title.clone();
    let (count, text) = steps::unfinished_markdown(mission);
    if count == 0 {
        return;
    }
    if let Err(error) = put_source(app, title, &text) {
        fail(app, error);
    }
}

/// Starts reading the chosen repositories off the window's thread.
pub(super) fn analyze(app: &mut App) -> Task<Msg> {
    let recent = app.settings.recent_folders.clone();
    let Some(state) = app.missions.wizard.as_mut().filter(|s| !s.pending()) else {
        return Task::none();
    };
    state.error = None;
    if let Err(error) = steps::check_selection(state, &recent) {
        state.error = Some(error);
        return Task::none();
    }
    state.analyzing = true;
    let selected = state.selected.clone();
    let source = state.source.clone();
    let previous = state.analyzed.clone();
    let editing = state.editing.is_some();
    app.missions.analysis_serial += 1;
    let run = app.missions.analysis_serial;
    crate::work::perform(
        async move { steps::inspect(&selected, &source, &previous, editing) },
        move |result| Msg::MissionAnalyzed(run, result),
    )
}

/// Takes what was read into the plan, unless the form moved on since.
pub(super) fn analyzed(app: &mut App, run: u64, result: Result<Inspected, String>) -> Task<Msg> {
    let current = run == app.missions.analysis_serial;
    let Some(state) = app
        .missions
        .wizard
        .as_mut()
        .filter(|s| current && s.analyzing && !s.saving)
    else {
        return Task::none();
    };
    state.analyzing = false;
    match result {
        Ok(found) => {
            steps::apply(state, found);
            let step = state.step;
            state.step = 1;
            go(app, step)
        }
        Err(error) => {
            state.error = Some(error);
            Task::none()
        }
    }
}

fn next(app: &mut App) -> Task<Msg> {
    let Some(state) = app.missions.wizard.as_mut().filter(|s| !s.pending()) else {
        return Task::none();
    };
    state.error = None;
    let checked = match state.step {
        0 => source_text(&state.source).map(|text| state.set_source(text)),
        2 => screen_text(&state.plan.constraints).map(|_| ()),
        3 => steps::check_tasks(state),
        4 => steps::check_workers(&state.plan),
        _ => return Task::none(),
    };
    let step = state.step;
    match checked {
        Ok(()) => go(app, step + 1),
        Err(error) => {
            load_task(app);
            fail(app, error);
            Task::none()
        }
    }
}

fn start_import(app: &mut App) -> u64 {
    if let Some(state) = app.missions.wizard.as_mut() {
        state.importing = true;
        state.error = None;
    }
    app.missions.analysis_serial += 1;
    app.missions.analysis_serial
}

/// Asks for documents and reads them off the window's thread.
fn choose_document(app: &mut App) -> Task<Msg> {
    if app
        .missions
        .wizard
        .as_ref()
        .is_none_or(WizardState::pending)
    {
        return Task::none();
    }
    let run = start_import(app);
    crate::work::perform(
        async {
            let picked = rfd::AsyncFileDialog::new()
                .add_filter("Markdown, text or PDF", &["md", "markdown", "txt", "pdf"])
                .pick_files()
                .await;
            let Some(files) = picked else {
                return Ok(None);
            };
            let mut names = Vec::new();
            let mut parts = Vec::new();
            for file in files {
                parts.push(read_document(file.path())?);
                names.push(file.file_name());
            }
            Ok(Some((names.join(", "), parts.join("\n\n"))))
        },
        move |result| Msg::Wizard(WizardMsg::Document(run, result)),
    )
}

/// The form an import of this number still belongs to.
fn imported(app: &mut App, run: u64) -> bool {
    let current = run == app.missions.analysis_serial;
    match app.missions.wizard.as_mut() {
        Some(state) if current && state.importing => {
            state.importing = false;
            true
        }
        _ => false,
    }
}

fn import_issue(app: &mut App) -> Task<Msg> {
    let recent = app.settings.recent_folders.clone();
    let user_data = app
        .locations
        .accounts
        .as_ref()
        .map(|locations| locations.user_data.clone());
    let Some(state) = app.missions.wizard.as_ref().filter(|s| !s.pending()) else {
        return Task::none();
    };
    let project = state.issue_project.clone();
    let id = state.issue_number.parse::<u64>().unwrap_or(0);
    if !recent.contains(&project) || id == 0 {
        fail(app, NO_ISSUE.into());
        return Task::none();
    }
    let run = start_import(app);
    let lookup = project.clone();
    crate::work::perform(
        async move { crate::delivery_load::load_work_item(user_data.as_deref(), &recent, &lookup, id) },
        move |result| Msg::Wizard(WizardMsg::IssueRead(run, project, id, Box::new(result))),
    )
}

fn issue_read(app: &mut App, project: String, id: u64, result: Result<WorkItem, String>) {
    let added = result.and_then(|item| {
        let body = if item.description.is_empty() {
            format!("- {}", item.title)
        } else {
            item.description
        };
        let criteria = if item.criteria.is_empty() {
            String::new()
        } else {
            format!("## Acceptance criteria\n{}", item.criteria)
        };
        let text = [format!("# {}", item.title), body, criteria]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        put_source(app, format!("issue {id}"), &text)
    });
    match added {
        Ok(()) => edit(app, |state| {
            if !state.selected.contains(&project) {
                state.selected.push(project);
            }
        }),
        Err(error) => fail(app, error),
    }
}

/// Digits typed into a number field; an empty field is kept as -1, which no plan accepts.
fn number(text: &str) -> Option<i64> {
    if text.is_empty() {
        return Some(-1);
    }
    text.chars()
        .all(|c| c.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

fn task_editor(app: &mut App, message: WizardMsg) {
    if editable(app).is_none() {
        return;
    }
    let editors = &mut app.missions.editors;
    let text = match &message {
        WizardMsg::Title(action) => typed(&mut editors.title, action.clone()),
        WizardMsg::Paths(action) => typed(&mut editors.paths, action.clone()),
        WizardMsg::Tests(action) => typed(&mut editors.tests, action.clone()),
        _ => None,
    };
    let Some(text) = text else {
        return;
    };
    edit(app, |state| {
        let Some(task) = state.current_task_mut() else {
            return;
        };
        match message {
            WizardMsg::Title(_) => task.title = text,
            WizardMsg::Paths(_) => task.paths = steps::split(&text),
            _ => task.tests = steps::lines(&text),
        }
    });
}

fn task_field(state: &mut WizardState, message: WizardMsg) {
    if let WizardMsg::Needs(text) = message {
        let mut ids = steps::split(&text);
        let mut seen = Vec::new();
        ids.retain(|id| {
            let new = !seen.contains(id);
            seen.push(id.clone());
            new
        });
        state.needs_text = text;
        if let Some(task) = state.current_task_mut() {
            task.needs = ids;
        }
        return;
    }
    let Some(task) = state.current_task_mut() else {
        return;
    };
    match message {
        WizardMsg::Milestone(text) => task.milestone = text,
        WizardMsg::Verify(text) => {
            task.verify_command = (!text.trim().is_empty()).then_some(text);
        }
        WizardMsg::Minutes(text) => task.minutes = number(&text).unwrap_or(task.minutes),
        WizardMsg::Quota(text) => task.quota = number(&text).unwrap_or(task.quota),
        _ => {}
    }
}

/// Applies one of the form's own messages.
pub(super) fn update(app: &mut App, message: WizardMsg) -> Task<Msg> {
    match message {
        WizardMsg::Step(step) => {
            let allowed = app.missions.wizard.as_ref().is_some_and(|s| {
                !s.saving && !s.importing && step >= s.first_step() && step < s.step
            });
            if allowed {
                return go(app, step);
            }
        }
        WizardMsg::Next => return next(app),
        WizardMsg::Mode(mode) => edit(app, |s| s.mode = ImportMode::of(&mode)),
        WizardMsg::ChooseDocument => return choose_document(app),
        WizardMsg::Document(run, result) => {
            if imported(app, run) {
                let added = result.and_then(|found| match found {
                    Some((names, text)) => put_source(app, names, &text),
                    None => Ok(()),
                });
                if let Err(error) = added {
                    fail(app, error);
                }
            }
        }
        WizardMsg::IssueProject(project) => edit(app, |s| s.issue_project = project),
        WizardMsg::IssueNumber(text) => edit(app, |s| {
            if text.chars().all(|c| c.is_ascii_digit()) {
                s.issue_number = text;
            }
        }),
        WizardMsg::ImportIssue => return import_issue(app),
        WizardMsg::IssueRead(run, project, id, result) => {
            if imported(app, run) {
                issue_read(app, project, id, *result);
            }
        }
        WizardMsg::ShowPrior => edit(app, |s| s.prior_shown = true),
        WizardMsg::Filter(text) => edit(app, |s| s.filter = text),
        WizardMsg::Constraints(action) => {
            if editable(app).is_some() {
                if let Some(text) = typed(&mut app.missions.editors.constraints, action) {
                    edit(app, |s| s.plan.constraints = text);
                }
            }
        }
        WizardMsg::Name(text) => edit(app, |s| s.plan.title = text),
        WizardMsg::Task(index) => {
            edit(app, |s| {
                s.task = index.min(s.plan.tasks.len().saturating_sub(1));
                s.error = None;
            });
            load_task(app);
        }
        WizardMsg::AddTask => {
            if let Some(Err(error)) = editable(app).map(steps::add_task) {
                fail(app, error);
            }
            load_task(app);
        }
        WizardMsg::RemoveTask => {
            let Some(state) = app.missions.wizard.as_ref().filter(|s| !s.pending()) else {
                return Task::none();
            };
            match steps::removable(state) {
                Ok((id, name)) => {
                    let ask = gate::remove_task_ask(&state.plan.title, &id, &name);
                    gate::open(&mut app.missions.ask, ask);
                }
                Err(error) => fail(app, error),
            }
        }
        message @ (WizardMsg::Title(_) | WizardMsg::Paths(_) | WizardMsg::Tests(_)) => {
            task_editor(app, message);
        }
        WizardMsg::TaskRepo(root) => {
            edit(app, |s| {
                if let Some(task) = s.current_task_mut() {
                    if !task.repo.is_empty() && task.repo != root {
                        task.paths.clear();
                    }
                    task.repo = root;
                }
            });
            load_task(app);
        }
        message @ (WizardMsg::Milestone(_)
        | WizardMsg::Verify(_)
        | WizardMsg::Needs(_)
        | WizardMsg::Minutes(_)
        | WizardMsg::Quota(_)) => edit(app, |s| task_field(s, message)),
        message => workers(app, message),
    }
    Task::none()
}

fn workers(app: &mut App, message: WizardMsg) {
    edit(app, |state| {
        let plan = &mut state.plan;
        match message {
            WizardMsg::Worker(id) => {
                let before = plan.workers.len();
                plan.workers.retain(|w| w.id != id);
                if plan.workers.len() == before {
                    plan.workers.extend(steps::worker(&id));
                }
            }
            WizardMsg::Parallel(text) => plan.parallel = number(&text).unwrap_or(plan.parallel),
            WizardMsg::Reserve(text) => plan.reserve = number(&text).unwrap_or(plan.reserve),
            WizardMsg::Retries(text) => plan.retries = number(&text).unwrap_or(plan.retries),
            WizardMsg::Autonomy(value) => {
                plan.autonomy = if value == "continuous" {
                    Autonomy::Continuous
                } else {
                    Autonomy::Step
                };
            }
            WizardMsg::Switching(on) => plan.allow_switch = Some(on),
            _ => {}
        }
    });
}

/// Saves the draft off the window's thread. An edit that would clear finished work names it and asks first.
pub(super) fn save(app: &mut App) -> Task<Msg> {
    let Some(state) = app.missions.wizard.as_mut().filter(|s| !s.pending()) else {
        return Task::none();
    };
    state.error = None;
    if state.step != 5 {
        return Task::none();
    }
    let existing = state
        .editing
        .as_ref()
        .and_then(|e| app.missions.missions.iter().find(|m| m.id == e.id));
    if let Some(mission) = existing {
        let lost = steps::lost_work(mission, &state.plan);
        if !lost.is_empty() {
            let ask = gate::replan_ask(mission, &lost);
            gate::open(&mut app.missions.ask, ask);
            return Task::none();
        }
    }
    run_save(app)
}

/// Stores the plan as a draft. Nothing starts: approval is its own confirmation on the board.
pub(super) fn run_save(app: &mut App) -> Task<Msg> {
    let recent = app.settings.recent_folders.clone();
    if let Ok(mut shared) = app.missions.folders.lock() {
        shared.clone_from(&recent);
    }
    let engine = app.missions.engine.clone();
    let folders = app.missions.folders.clone();
    let readings = app.missions.readings.clone();
    let Some(state) = app.missions.wizard.as_mut().filter(|s| !s.pending()) else {
        return Task::none();
    };
    state.saving = true;
    let plan = state.plan.clone();
    let selected = state.selected.clone();
    let editing = state.editing.clone();
    crate::work::perform(
        async move {
            save_plan(
                engine,
                &missions_dir(),
                folders,
                &readings,
                &recent,
                &selected,
                plan,
                editing.as_ref().map(|e| (e.id.as_str(), e.revision)),
            )
        },
        Msg::MissionSaved,
    )
}

/// The save finished: the new draft is selected and the list is read again; a failure stays on the form.
pub(super) fn saved(app: &mut App, result: Result<(Engine, String), String>) -> Task<Msg> {
    match result {
        Ok((engine, id)) => {
            app.missions.engine = Some(engine);
            close(app);
            app.missions.next_refresh = None;
            select_mission(app, id);
            missions_read(app)
        }
        Err(error) => {
            if let Some(state) = app.missions.wizard.as_mut() {
                state.saving = false;
                state.error = Some(error);
            }
            Task::none()
        }
    }
}
