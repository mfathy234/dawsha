//! The Missions layout's messages: the list read on a throttle, selection, the New mission form, the confirmed commands, and the
//! diff and merge of a task's branch. The engine and file work runs off the window's thread; each read or save waits until the
//! one before it has finished.

use super::{App, Layout, Msg};
use crate::accounts_worker::AccountsJob;
use crate::missions_ui::gate::{self, Ask, Effect, MissionAction};
use crate::missions_ui::service::{create_draft, load, missions_dir, record_merge, replan_draft};
use crate::missions_ui::tasks::{self, ShownDiff};
use crate::missions_ui::wizard::{inspect_repositories, validate, WizardDraft};
use crate::missions_ui::{
    Editing, Engine, Loaded, MissionTab, MissionsState, WizardState, REFRESH_EVERY,
};
use crate::panel::LIMITS_REFRESH;
use dawsha_missions::engine::Command;
use dawsha_missions::merge::{diff_task, merge_task, TaskMerge, TaskRefs};
use dawsha_missions::paths::same_location;
use dawsha_missions::AGENTS;
use iced::widget::text_editor;
use iced::Task;
use std::path::Path;
use std::time::Instant;

/// Opens the Missions layout: the list is read at once.
pub(super) fn missions_show(app: &mut App) -> Task<Msg> {
    app.missions.next_refresh = None;
    missions_read(app)
}

/// Reads the list again when the layout is open and the throttle has passed.
pub(super) fn missions_tick(app: &mut App, now: Instant) -> Task<Msg> {
    if app.layout != Layout::Missions || !app.missions.refresh_due(now) {
        return Task::none();
    }
    missions_read(app)
}

/// Starts a read of the missions off the window's thread; none starts while another read or save runs. The read also lets the
/// engine dispatch, so a worker starts as soon as a fresh reading arrives.
pub(super) fn missions_read(app: &mut App) -> Task<Msg> {
    if app.missions.busy {
        return Task::none();
    }
    app.missions.busy = true;
    app.missions.next_refresh = Some(Instant::now() + REFRESH_EVERY);
    sync_folders(app);
    refresh_readings(app);
    let existing = app.missions.engine.clone();
    let folders = app.missions.folders.clone();
    let readings = app.missions.readings.clone();
    Task::perform(
        async move { load(existing, &missions_dir(), folders, &readings) },
        Msg::MissionsLoaded,
    )
}

/// Asks the accounts worker for the limits that are due, as the Accounts tab does, so the engine has a reading to check.
fn refresh_readings(app: &mut App) {
    let now = Instant::now();
    let due = app
        .missions
        .readings_refreshed_at
        .is_none_or(|at| now.duration_since(at) >= LIMITS_REFRESH);
    if !due || app.accounts.busy() {
        return;
    }
    app.missions.readings_refreshed_at = Some(now);
    let locations = app.locations.accounts.clone();
    if let Err(error) = app
        .accounts
        .submit(locations, AccountsJob::Refresh { force: false })
    {
        app.missions.notice = Some(error);
    }
}

/// The read finished: the list is kept and the selection follows it. An empty list that has just changed opens the New mission form, as the Electron window does.
pub(super) fn missions_loaded(app: &mut App, result: Result<Loaded, String>) {
    app.missions.busy = false;
    match result {
        Ok(loaded) => {
            let changed = !app.missions.loaded || app.missions.missions != loaded.missions;
            app.missions.engine = Some(loaded.engine);
            app.missions.loaded = true;
            app.missions.error = None;
            app.missions.missions = loaded.missions;
            keep_selection(&mut app.missions);
            if changed && app.missions.missions.is_empty() && app.missions.wizard.is_none() {
                open_wizard(app);
            }
        }
        Err(error) => app.missions.error = Some(error),
    }
}

/// Shows a mission, from the top of its board.
pub(super) fn select_mission(app: &mut App, id: String) {
    app.missions.selected = Some(id);
    app.missions.task = 0;
    app.missions.tab = MissionTab::Tasks;
}

/// Shows the task at this index in the details panel.
pub(super) fn select_task(app: &mut App, index: usize) {
    app.missions.task = index;
}

/// Changes the tab; the Review tab first shows its first task waiting for review.
pub(super) fn set_tab(app: &mut App, tab: MissionTab) {
    app.missions.tab = tab;
    if tab != MissionTab::Review {
        return;
    }
    let first = app.missions.current().and_then(|m| {
        crate::missions_ui::board::review_indexes(m)
            .first()
            .copied()
    });
    if let Some(index) = first {
        app.missions.task = index;
    }
}

/// Opens the New mission form, with the current folder chosen when it is a recent folder.
pub(super) fn open_wizard(app: &mut App) {
    let recent = &app.settings.recent_folders;
    let folder = app
        .settings
        .folder
        .clone()
        .filter(|f| recent.contains(f))
        .or_else(|| recent.first().cloned());
    reset_goal(app);
    app.missions.wizard = Some(WizardState {
        draft: WizardDraft {
            repositories: folder.iter().cloned().collect(),
            folder,
            ..WizardDraft::default()
        },
        saving: false,
        analyzing: false,
        error: None,
        editing: None,
        analysis: None,
    });
}

/// Opens the New mission form on the selected mission to replan it. The plan keeps no goal text, so the goal is typed again.
pub(super) fn edit_plan(app: &mut App) {
    let Some(m) = app.missions.current().cloned() else {
        return;
    };
    if m.status == "running" || m.tasks.iter().any(|t| t.active) {
        return;
    }
    let recent = app.settings.recent_folders.clone();
    let folder = m
        .plan
        .tasks
        .first()
        .and_then(|t| {
            recent
                .iter()
                .find(|f| same_location(Path::new(f), Path::new(&t.repo)))
        })
        .cloned()
        .or_else(|| recent.first().cloned());
    let agent = m
        .plan
        .workers
        .first()
        .map(|w| w.provider.clone())
        .unwrap_or_else(|| AGENTS[0].into());
    reset_goal(app);
    app.missions.wizard = Some(WizardState {
        draft: WizardDraft {
            goal: String::new(),
            repositories: folder.iter().cloned().collect(),
            folder,
            agent,
            cap: m.plan.parallel,
        },
        saving: false,
        analyzing: false,
        error: None,
        editing: Some(Editing {
            id: m.id.clone(),
            revision: m.revision,
        }),
        analysis: None,
    });
}

fn reset_goal(app: &mut App) {
    app.missions.goal = text_editor::Content::new();
    app.missions.loaded_goal = None;
    app.missions.pending_load = None;
}

/// Closes the New mission form without saving.
pub(super) fn cancel_wizard(app: &mut App) {
    app.missions.wizard = None;
    app.missions.pending_load = None;
}

/// Changes the form's draft, unless a save is running. A running analysis no longer describes it and is dropped.
pub(super) fn edit_wizard(app: &mut App, edit: impl FnOnce(&mut WizardDraft)) {
    if let Some(wizard) = app.missions.wizard.as_mut().filter(|w| !w.saving) {
        edit(&mut wizard.draft);
        wizard.analyzing = false;
        wizard.error = None;
        wizard.analysis = None;
    }
}

/// Analyzes the current goal against its selected repositories off the window's thread and keeps the result as a preview.
pub(super) fn analyze_wizard(app: &mut App) -> Task<Msg> {
    let Some(wizard) = app
        .missions
        .wizard
        .as_mut()
        .filter(|w| !w.saving && !w.analyzing)
    else {
        return Task::none();
    };
    let draft = wizard.draft.clone();
    let recent = app.settings.recent_folders.clone();
    wizard.analyzing = true;
    app.missions.analysis_serial += 1;
    let run = app.missions.analysis_serial;
    Task::perform(
        async move { inspect_repositories(&draft, &recent) },
        move |result| Msg::MissionAnalyzed(run, result),
    )
}

/// Stores the preview result in the open wizard and leaves saving for the separate Save draft action.
pub(super) fn wizard_analyzed(
    app: &mut App,
    run: u64,
    result: Result<dawsha_missions::planning::Analysis, String>,
) {
    let current = run == app.missions.analysis_serial;
    if let Some(wizard) = app
        .missions
        .wizard
        .as_mut()
        .filter(|w| current && w.analyzing && !w.saving)
    {
        wizard.analyzing = false;
        match result {
            Ok(analysis) => {
                wizard.error = None;
                wizard.analysis = Some(analysis);
            }
            Err(error) => {
                wizard.analysis = None;
                wizard.error = Some(error);
            }
        }
    }
}

/// Loads unfinished tasks from a saved mission into the goal editor; it does not change the saved mission. Text the
/// person typed is only replaced after they agree.
pub(super) fn load_saved_mission(app: &mut App, id: &str) {
    if !app
        .missions
        .wizard
        .as_ref()
        .is_some_and(|wizard| !wizard.saving)
    {
        return;
    }
    let typed = app.missions.goal.text();
    if !typed.trim().is_empty() && app.missions.loaded_goal.as_deref() != Some(typed.as_str()) {
        app.missions.pending_load = Some(id.to_string());
        return;
    }
    replace_goal(app, id);
}

/// The person agreed to replace their goal text.
pub(super) fn confirm_load(app: &mut App) {
    if let Some(id) = app.missions.pending_load.take() {
        replace_goal(app, &id);
    }
}

fn replace_goal(app: &mut App, id: &str) {
    let Some(mission) = app
        .missions
        .missions
        .iter()
        .find(|mission| mission.id == id)
    else {
        return;
    };
    let mut source = format!("# {}\n\n", mission.plan.title);
    for (index, task) in mission.plan.tasks.iter().enumerate() {
        if mission
            .tasks
            .get(index)
            .is_some_and(|view| view.state == "done")
        {
            continue;
        }
        source.push_str("## ");
        source.push_str(&task.milestone);
        source.push_str("\n- ");
        source.push_str(&task.title);
        if !task.paths.is_empty() {
            source.push_str("\n  - Files: ");
            source.push_str(&task.paths.join(", "));
        }
        for check in &task.tests {
            source.push_str("\n  - Acceptance: ");
            source.push_str(check);
        }
        source.push_str("\n\n");
    }
    if source.trim_end() == format!("# {}", mission.plan.title) {
        return;
    }
    app.missions.goal = text_editor::Content::with_text(source.trim());
    let text = app.missions.goal.text();
    app.missions.loaded_goal = Some(text.clone());
    edit_wizard(app, |draft| draft.goal = text);
}

/// Applies an edit to the goal editor and keeps the draft's goal in step with it, unless a save is running.
pub(super) fn edit_goal(app: &mut App, action: text_editor::Action) {
    if app.missions.wizard.as_ref().is_some_and(|w| w.saving) {
        return;
    }
    app.missions.goal.perform(action);
    let text = app.missions.goal.text();
    edit_wizard(app, |draft| draft.goal = text);
}

/// Checks the form and saves it off the window's thread. A form that does not pass its checks says why and stays open. An edit
/// that would reset saved work asks first.
pub(super) fn save_wizard(app: &mut App) -> Task<Msg> {
    let recent = app.settings.recent_folders.clone();
    let Some(wizard) = app
        .missions
        .wizard
        .as_mut()
        .filter(|w| !w.saving && !w.analyzing)
    else {
        return Task::none();
    };
    if wizard.analysis.is_none() {
        wizard.error = Some("Analyze the repositories before saving the draft.".into());
        return Task::none();
    }
    if let Err(error) = validate(&wizard.draft, &recent) {
        wizard.error = Some(error);
        return Task::none();
    }
    if let Some(ask) = replan_question(app) {
        gate::open(&mut app.missions.ask, ask);
        return Task::none();
    }
    run_save(app)
}

/// The question an edit asks first: only when the mission has a checkpoint or a finished task the new plan may reset.
fn replan_question(app: &App) -> Option<Ask> {
    let editing = app.missions.wizard.as_ref()?.editing.as_ref()?;
    let m = app.missions.missions.iter().find(|m| m.id == editing.id)?;
    let saved_work = m
        .tasks
        .iter()
        .any(|t| t.checkpoint.is_some() || t.state == "done");
    saved_work.then(|| gate::replan_ask(m))
}

/// Makes the draft a new mission, or replans the mission being edited, off the window's thread.
fn run_save(app: &mut App) -> Task<Msg> {
    let recent = app.settings.recent_folders.clone();
    let Some(wizard) = app.missions.wizard.as_mut().filter(|w| !w.saving) else {
        return Task::none();
    };
    wizard.saving = true;
    wizard.error = None;
    let draft = wizard.draft.clone();
    let editing = wizard.editing.clone();
    sync_folders(app);
    let existing = app.missions.engine.clone();
    let folders = app.missions.folders.clone();
    let readings = app.missions.readings.clone();
    Task::perform(
        async move {
            match editing {
                Some(edit) => replan_draft(
                    existing,
                    &missions_dir(),
                    folders,
                    &readings,
                    &recent,
                    &draft,
                    (&edit.id, edit.revision),
                ),
                None => create_draft(
                    existing,
                    &missions_dir(),
                    folders,
                    &readings,
                    &recent,
                    &draft,
                ),
            }
        },
        Msg::MissionSaved,
    )
}

/// The save finished: the new draft is selected and the list is read again; a failure stays on the form.
pub(super) fn wizard_saved(app: &mut App, result: Result<(Engine, String), String>) -> Task<Msg> {
    match result {
        Ok((engine, id)) => {
            app.missions.engine = Some(engine);
            app.missions.wizard = None;
            app.missions.next_refresh = None;
            select_mission(app, id);
            missions_read(app)
        }
        Err(error) => {
            if let Some(wizard) = app.missions.wizard.as_mut() {
                wizard.saving = false;
                wizard.error = Some(error);
            }
            Task::none()
        }
    }
}

/// Asks the person to confirm a command on the selected mission; nothing is sent until they confirm.
pub(super) fn ask_action(app: &mut App, action: MissionAction, index: usize) {
    let ask = app
        .missions
        .current()
        .and_then(|m| gate::ask_for(m, action, index));
    if let Some(ask) = ask {
        gate::open(&mut app.missions.ask, ask);
    }
}

/// Dismisses the question; the command does not run.
pub(super) fn cancel_ask(app: &mut App) {
    gate::cancel(&mut app.missions.ask);
}

/// Runs the confirmed question's effect: an engine command, a merge, or the replan. Nothing runs without the confirmation.
pub(super) fn confirm_ask(app: &mut App) -> Task<Msg> {
    let Some(ask) = gate::take_confirmed(&mut app.missions.ask) else {
        return Task::none();
    };
    match ask.effect {
        Effect::Command(command) => command_task(app, ask.mission_id, ask.revision, command),
        Effect::Merge(refs) => merge_now(refs, ask.mission_id),
        Effect::Replan => run_save(app),
    }
}

/// Sends a confirmed command to the engine off the window's thread.
fn command_task(app: &mut App, id: String, revision: i64, command: Command) -> Task<Msg> {
    let Some(engine) = app.missions.engine.clone() else {
        app.missions.notice = Some("The Missions engine is not running yet.".into());
        return Task::none();
    };
    Task::perform(
        async move { engine.0.command(&id, revision, command) },
        Msg::MissionCommanded,
    )
}

/// The command finished: its error is shown, and the list is read again either way.
pub(super) fn command_done(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    app.missions.notice = result.err();
    app.missions.next_refresh = None;
    missions_read(app)
}

/// Reads the diff of the task at this index for the details panel.
pub(super) fn inspect_diff(app: &mut App, index: usize) -> Task<Msg> {
    request_diff(app, index, false)
}

/// Reads the diff of the task at this index first, so the merge can be asked for with its target.
pub(super) fn merge_request(app: &mut App, index: usize) -> Task<Msg> {
    request_diff(app, index, true)
}

fn request_diff(app: &mut App, index: usize, merge: bool) -> Task<Msg> {
    let Some(m) = app.missions.current().cloned() else {
        return Task::none();
    };
    let recent = app.settings.recent_folders.clone();
    let refs = match tasks::task_refs(&m, index, merge, &recent) {
        Ok(refs) => refs,
        Err(error) => {
            app.missions.notice = Some(error);
            return Task::none();
        }
    };
    let mission_id = m.id.clone();
    let read = refs.clone();
    Task::perform(
        async move {
            diff_task(&read).map(|diff| ShownDiff {
                mission_id,
                index,
                diff,
            })
        },
        move |shown| Msg::MissionDiffed { merge, refs, shown },
    )
}

/// The diff was read: it is shown, and for a merge the merge question is opened with its target.
pub(super) fn diff_read(
    app: &mut App,
    merge: bool,
    refs: TaskRefs,
    shown: Result<ShownDiff, String>,
) {
    let shown = match shown {
        Ok(shown) => shown,
        Err(error) => {
            app.missions.notice = Some(error);
            return;
        }
    };
    app.missions.diff = Some(shown.clone());
    if !merge {
        return;
    }
    if shown.diff.target.is_empty() {
        app.missions.notice =
            Some("Check out a branch in the project first. It is on a detached HEAD.".into());
        return;
    }
    let Some(m) = app.missions.current().cloned() else {
        return;
    };
    if m.id != shown.mission_id {
        return;
    }
    let ask = gate::merge_ask(&m, shown.index, refs, &shown.diff.target);
    gate::open(&mut app.missions.ask, ask);
}

fn merge_now(refs: TaskRefs, mission_id: String) -> Task<Msg> {
    let root = missions_dir();
    Task::perform(
        async move {
            let merged: TaskMerge = merge_task(&refs)?;
            let note = record_merge(&root, &mission_id, &refs.task_id).err();
            Ok((merged, note))
        },
        Msg::MissionMerged,
    )
}

/// The merge finished: its result is shown, and the list is read again either way.
pub(super) fn merged(
    app: &mut App,
    result: Result<(TaskMerge, Option<String>), String>,
) -> Task<Msg> {
    app.missions.notice = Some(match result {
        Ok((merge, None)) => format!("Merged {} into {}.", merge.branch, merge.target),
        Ok((merge, Some(note))) => format!(
            "Merged {} into {}. The merge could not be recorded in Dawsha: {note}",
            merge.branch, merge.target
        ),
        Err(error) => error,
    });
    app.missions.next_refresh = None;
    missions_read(app)
}

/// Stops every running worker and refuses new work, as the window closes.
pub(super) fn close_engine(app: &App) {
    if let Some(engine) = &app.missions.engine {
        engine.0.close();
    }
}

fn sync_folders(app: &App) {
    if let Ok(mut shared) = app.missions.folders.lock() {
        *shared = app.settings.recent_folders.clone();
    }
}

fn keep_selection(state: &mut MissionsState) {
    state.selected = state.current().map(|m| m.id.clone());
    let tasks = state.current().map_or(0, |m| m.tasks.len());
    if state.task >= tasks {
        state.task = 0;
    }
}
