//! The Missions layout's messages: the list read on a throttle, selection, the New mission form and the confirmed commands.
//! The engine and file work runs off the window's thread; each read or save waits until the one before it has finished.

use super::{App, Layout, Msg};
use crate::missions_ui::gate::{self, MissionAction};
use crate::missions_ui::service::{create_draft, load, missions_dir};
use crate::missions_ui::wizard::{validate, WizardDraft};
use crate::missions_ui::{Engine, Loaded, MissionTab, MissionsState, WizardState, REFRESH_EVERY};
use iced::Task;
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

/// Starts a read of the missions off the window's thread; none starts while another read or save runs.
pub(super) fn missions_read(app: &mut App) -> Task<Msg> {
    if app.missions.busy {
        return Task::none();
    }
    app.missions.busy = true;
    app.missions.next_refresh = Some(Instant::now() + REFRESH_EVERY);
    sync_folders(app);
    let existing = app.missions.engine.clone();
    let folders = app.missions.folders.clone();
    Task::perform(
        async move { load(existing, &missions_dir(), folders) },
        Msg::MissionsLoaded,
    )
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
    app.missions.wizard = Some(WizardState {
        draft: WizardDraft {
            folder,
            ..WizardDraft::default()
        },
        saving: false,
        error: None,
    });
}

/// Closes the New mission form without saving.
pub(super) fn cancel_wizard(app: &mut App) {
    app.missions.wizard = None;
}

/// Changes the form's draft, unless a save is running.
pub(super) fn edit_wizard(app: &mut App, edit: impl FnOnce(&mut WizardDraft)) {
    if let Some(wizard) = app.missions.wizard.as_mut().filter(|w| !w.saving) {
        edit(&mut wizard.draft);
        wizard.error = None;
    }
}

/// Saves the draft off the window's thread. A form that does not pass its checks says why and stays open.
pub(super) fn save_wizard(app: &mut App) -> Task<Msg> {
    let recent = app.settings.recent_folders.clone();
    let Some(wizard) = app.missions.wizard.as_mut().filter(|w| !w.saving) else {
        return Task::none();
    };
    if let Err(error) = validate(&wizard.draft, &recent) {
        wizard.error = Some(error);
        return Task::none();
    }
    wizard.saving = true;
    wizard.error = None;
    let draft = wizard.draft.clone();
    sync_folders(app);
    let existing = app.missions.engine.clone();
    let folders = app.missions.folders.clone();
    Task::perform(
        async move { create_draft(existing, &missions_dir(), folders, &recent, &draft) },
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

/// Sends the confirmed command to the engine off the window's thread.
pub(super) fn confirm_ask(app: &mut App) -> Task<Msg> {
    let Some(ask) = gate::take_confirmed(&mut app.missions.ask) else {
        return Task::none();
    };
    let Some(engine) = app.missions.engine.clone() else {
        app.missions.notice = Some("The Missions engine is not running yet.".into());
        return Task::none();
    };
    Task::perform(
        async move { engine.0.command(&ask.mission_id, ask.revision, ask.command) },
        Msg::MissionCommanded,
    )
}

/// The command finished: its error is shown, and the list is read again either way.
pub(super) fn command_done(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    app.missions.notice = result.err();
    app.missions.next_refresh = None;
    missions_read(app)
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
