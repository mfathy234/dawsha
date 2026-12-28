//! The Missions layout's messages: the list read on a throttle, selection, the confirmed commands, and the diff and merge of a
//! task's branch. The engine and file work runs off the window's thread; each read or save waits until the
//! one before it has finished.

use super::{missions_wizard, App, Layout, Msg};
use crate::accounts_worker::AccountsJob;
use crate::missions_ui::gate::{self, Effect, MissionAction};
use crate::missions_ui::service::{has_saved, hold, load, missions_dir, record_merge};
use crate::missions_ui::tasks::{self, ShownDiff};
use crate::missions_ui::{Loaded, MissionTab, MissionsState, REFRESH_EVERY};
use crate::panel::LIMITS_REFRESH;
use dawsha_missions::engine::Command;
use dawsha_missions::merge::{diff_task, merge_task, TaskMerge, TaskRefs};
use iced::widget::{operation, scrollable::AbsoluteOffset};
use iced::Task;
use std::time::{Duration, Instant};

/// How much longer than on the open screen the background waits between looks.
const BACKGROUND_EXTRA: Duration = Duration::from_secs(26);

/// The scroll area of the task's panel.
pub const DETAILS: &str = "mission-details";

/// Opens the Missions layout: the list is read at once.
pub(super) fn missions_show(app: &mut App) -> Task<Msg> {
    app.missions.next_refresh = None;
    missions_read(app)
}

/// Starts the engine when the app starts, so saved missions run without the screen being opened. A
/// mission the person paused or stopped stays so.
pub fn missions_start(app: &mut App) -> Task<Msg> {
    let root = missions_dir();
    if !has_saved(&root) || !hold(&root) {
        return Task::none();
    }
    missions_read(app)
}

/// Whether a running mission is due a look from the background, where a quota wait is retried.
fn background_due(state: &MissionsState, now: Instant) -> bool {
    state.engine.is_some()
        && !state.busy
        && state.missions.iter().any(|m| m.status == "running")
        && state
            .next_refresh
            .is_none_or(|at| now >= at + BACKGROUND_EXTRA)
}

/// Reads the list again when the layout is open and the throttle has passed.
pub(super) fn missions_tick(app: &mut App, now: Instant) -> Task<Msg> {
    // A worker that ended is the only way a mission finishes unseen, so only that asks for a read.
    if let Some(finished) = app.missions.engine.as_ref().map(|e| e.0.finished_workers()) {
        if finished != app.missions.finished_seen && !app.missions.busy {
            app.missions.finished_seen = finished;
            return missions_read(app);
        }
    }
    if app.layout != Layout::Missions {
        return if background_due(&app.missions, now) {
            missions_read(app)
        } else {
            Task::none()
        };
    }
    if !app.missions.refresh_due(now) {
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
    crate::work::perform(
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

/// The read finished: the list is kept and the selection follows it. An empty list that has just changed opens the New mission form, as the Dawsha 1 window does.
pub(super) fn missions_loaded(app: &mut App, result: Result<Loaded, String>) {
    app.missions.busy = false;
    match result {
        Ok(loaded) => {
            let changed = !app.missions.loaded || app.missions.missions != loaded.missions;
            let done: Vec<String> =
                loaded
                    .missions
                    .iter()
                    .filter(|mission| {
                        mission.status == "complete"
                            && app.missions.missions.iter().any(|before| {
                                before.id == mission.id && before.status != "complete"
                            })
                    })
                    .map(|mission| mission.plan.title.clone())
                    .collect();
            for name in done {
                let key = format!("mission:{name}");
                let news = crate::news::News::new(crate::news::Kind::Job, key, &name)
                    .opens(crate::news::Open::Missions);
                super::news::tell(app, news);
                super::pip_life::happened(app, crate::pip_life::PipEvent::Mission { name });
            }
            app.missions.engine = Some(loaded.engine);
            app.missions.loaded = true;
            app.missions.error = None;
            app.missions.missions = loaded.missions;
            keep_selection(&mut app.missions);
            if app.layout == Layout::Missions
                && changed
                && app.missions.missions.is_empty()
                && app.missions.wizard.is_none()
            {
                missions_wizard::open(app);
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
pub(super) fn select_task(app: &mut App, index: usize) -> Task<Msg> {
    app.missions.task = index;
    app.missions.next_worker = 0;
    operation::scroll_to(DETAILS, AbsoluteOffset { x: 0.0, y: 0.0 })
}

/// Opens or closes an output or a file's patch in the details panel.
pub(super) fn toggle_log(app: &mut App, key: String) {
    let open = &mut app.missions.open_logs;
    match open.iter().position(|k| k == &key) {
        Some(at) => {
            open.remove(at);
        }
        None => open.push(key),
    }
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
        Effect::Replan => missions_wizard::run_save(app),
        Effect::RemoveTask(id) => {
            missions_wizard::remove_task(app, &id);
            Task::none()
        }
        Effect::Discard => {
            missions_wizard::discard(app);
            Task::none()
        }
    }
}

/// Sends a confirmed command to the engine off the window's thread.
fn command_task(app: &mut App, id: String, revision: i64, command: Command) -> Task<Msg> {
    let Some(engine) = app.missions.engine.clone() else {
        app.missions.notice = Some("The Missions engine is not running yet.".into());
        return Task::none();
    };
    crate::work::perform(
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
    let recent = app.settings.project_folders();
    let refs = match tasks::task_refs(&m, index, merge, &recent) {
        Ok(refs) => refs,
        Err(error) => {
            app.missions.notice = Some(error);
            return Task::none();
        }
    };
    let mission_id = m.id.clone();
    let read = refs.clone();
    crate::work::perform(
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
    crate::work::perform(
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
        *shared = app.settings.project_folders();
    }
}

fn keep_selection(state: &mut MissionsState) {
    state.selected = state.current().map(|m| m.id.clone());
    let tasks = state.current().map_or(0, |m| m.tasks.len());
    if state.task >= tasks {
        state.task = 0;
    }
}
