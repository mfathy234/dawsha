//! The checks found in a project that has none picked, for the Checks tab to offer.

use super::checks::{commands_of, project_of};
use super::*;
use crate::check_finder::{find_checks, CheckKind, Found};
use crate::sessions_prefs::SideTab;
use dawsha_core::local_path::stays_local;
use dawsha_turns::checks::MAX_CHECKS;

/// What the tab offers for one folder.
#[derive(Debug, Clone)]
pub struct Offer {
    pub project: String,
    pub folder: String,
    /// None while the folder is read.
    pub checks: Option<Vec<(Found, bool)>>,
}

/// The project and folder of the session on the Checks tab, when nothing is picked for that project.
fn wanted(app: &App) -> Option<(String, String)> {
    if app.side_tab_on_screen() != Some(SideTab::Checks) {
        return None;
    }
    let session = app.panes.get(app.focused)?.snapshot.session;
    let project = project_of(app, session)?;
    if app.settings.turn_checks.contains_key(&project) {
        return None;
    }
    Some((project, folder_of(app, session)?))
}

/// Reads the folder once when the tab comes to show it. Cheap otherwise.
pub(super) fn look(app: &mut App) -> Task<Msg> {
    let Some((project, folder)) = wanted(app) else {
        app.turns.offer = None;
        return Task::none();
    };
    let held = app.turns.offer.as_ref();
    if held.is_some_and(|offer| offer.folder == folder && offer.project == project) {
        return Task::none();
    }
    app.turns.offer = Some(Offer {
        project,
        folder: folder.clone(),
        checks: None,
    });
    let saved = app.settings.run_commands.clone();
    let read = folder.clone();
    crate::work::perform(
        async move {
            let path = Path::new(&read);
            if !is_local(path) || !stays_local(path) {
                return Err("Checks cannot run in a network folder.".to_string());
            }
            let commands = commands_of(&read, &saved)?;
            Ok(find_checks(path, &commands))
        },
        move |result| msg(TurnMsg::FoundRead(folder.clone(), result)),
    )
}

pub(super) fn read_done(app: &mut App, folder: String, result: Result<Vec<Found>, String>) {
    let Some(offer) = app.turns.offer.as_mut().filter(|o| o.folder == folder) else {
        return;
    };
    let found = result.unwrap_or_else(|error| {
        app.status = error;
        Vec::new()
    });
    let checks = found.into_iter().enumerate().map(|(at, check)| {
        let ticked = check.kind != CheckKind::Lint && at < MAX_CHECKS;
        (check, ticked)
    });
    offer.checks = Some(checks.collect());
}

pub(super) fn tick_one(app: &mut App, id: String, on: bool) {
    let Some(checks) = app.turns.offer.as_mut().and_then(|o| o.checks.as_mut()) else {
        return;
    };
    let ticked = checks.iter().filter(|(_, ticked)| *ticked).count();
    if on && ticked >= MAX_CHECKS {
        app.status = format!("Pick at most {MAX_CHECKS} checks.");
        return;
    }
    for (check, ticked) in checks.iter_mut() {
        if check.command.id == id {
            *ticked = on;
        }
    }
}

/// Keeps the ticked checks for the project; failures go back to the agent, as the card says.
pub(super) fn use_them(app: &mut App) {
    let Some(offer) = app.turns.offer.as_ref() else {
        return;
    };
    let ids: Vec<String> = offer
        .checks
        .iter()
        .flatten()
        .filter(|(_, ticked)| *ticked)
        .map(|(check, _)| check.command.id.clone())
        .collect();
    if ids.is_empty() {
        app.status = "Tick at least one check.".to_string();
        return;
    }
    let project = offer.project.clone();
    app.turns.offer = None;
    change_settings(app, move |settings| {
        settings.turn_checks.insert(
            project.clone(),
            TurnChecksConfig {
                command_ids: ids.clone(),
                auto_send: true,
            },
        );
    });
}
