//! The Skills tab's messages: scanning, the Dawsha skill's install and removal (Remove waits for confirmation), exports and
//! copying a path. The file work runs off the window's thread; each message waits until only one such read or change runs.

use super::{App, Msg};
use crate::skills_service::{
    change_dawsha_skill, export_many, export_one, load_skills, SkillExport, SkillOp,
    SkillsLocations, SkillsUpdate,
};
use crate::skills_view::export_summary;
use iced::Task;
use std::path::PathBuf;

/// What a busy-guarded action needs from the window: where the skills live and which folders are projects.
type Start = (Option<SkillsLocations>, Vec<PathBuf>);

/// Marks the Skills tab busy and returns what the work needs, or None while another skill action is running.
fn begin(app: &mut App) -> Option<Start> {
    if app.panel.skills.busy {
        return None;
    }
    app.panel.skills.busy = true;
    app.panel.skills.error = None;
    app.panel.skills.message = None;
    let projects = app
        .settings
        .project_folders()
        .iter()
        .map(PathBuf::from)
        .collect::<Vec<PathBuf>>();
    Some((app.locations.skills.clone(), projects))
}

/// Scans the installed skills and agents.
pub(super) fn skills_read(app: &mut App) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move { load_skills(locations.as_ref(), &projects) },
        Msg::SkillsLoaded,
    )
}

/// Opens the Skills tab: scans once, then keeps the list until Refresh.
pub(super) fn skills_show(app: &mut App) -> Task<Msg> {
    if app.panel.skills.entries.is_some() {
        return Task::none();
    }
    skills_read(app)
}

/// The scan finished: the list and the Dawsha skill's state, or why it could not be read.
pub(super) fn skills_loaded(app: &mut App, result: Result<SkillsUpdate, String>) {
    let state = &mut app.panel.skills;
    state.busy = false;
    match result {
        Ok(update) => {
            state.entries = Some(update.entries);
            state.status = Some(update.status);
            state.error = None;
        }
        Err(error) => state.error = Some(error),
    }
}

/// Installs the Dawsha skill now; Remove goes through [`ask_remove`] and [`confirm_remove`].
pub(super) fn change_skill(app: &mut App, op: SkillOp) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    let for_task = op.clone();
    crate::work::perform(
        async move { change_dawsha_skill(locations.as_ref(), &for_task, &projects) },
        move |result| Msg::SkillChanged(op, result),
    )
}

/// The Dawsha skill changed: the list and the state are refreshed, and a sentence says what happened.
pub(super) fn skill_changed(app: &mut App, op: SkillOp, result: Result<SkillsUpdate, String>) {
    let installed = op != SkillOp::Remove;
    let differs = result
        .as_ref()
        .map_or_else(|_| Vec::new(), |u| u.differs.clone());
    let succeeded = result.is_ok() && differs.is_empty();
    skills_loaded(app, result);
    app.panel.skills.replace = differs;
    if succeeded {
        app.panel.skills.message = Some(if installed {
            "Installed the Dawsha skill".into()
        } else {
            "Removed the Dawsha skill".into()
        });
    }
}

pub(super) fn cancel_replace(app: &mut App) {
    app.panel.skills.replace.clear();
}

/// Writes over the files the person agreed to replace.
pub(super) fn confirm_replace(app: &mut App) -> Task<Msg> {
    if app.panel.skills.busy || app.panel.skills.replace.is_empty() {
        return Task::none();
    }
    app.panel.skills.replace.clear();
    change_skill(app, SkillOp::Replace)
}

/// Asks the user to confirm removing the Dawsha skill; nothing changes until they confirm.
pub(super) fn ask_remove(app: &mut App) {
    app.panel.skills.confirm_remove = true;
}

pub(super) fn cancel_remove(app: &mut App) {
    app.panel.skills.confirm_remove = false;
}

/// Runs the confirmed removal. While another action runs the question stays open, so it can be confirmed then.
pub(super) fn confirm_remove(app: &mut App) -> Task<Msg> {
    if app.panel.skills.busy || !app.panel.skills.confirm_remove {
        return Task::none();
    }
    app.panel.skills.confirm_remove = false;
    change_skill(app, SkillOp::Remove)
}

/// Exports one skill or agent into a folder the user picks.
pub(super) fn export_skill(app: &mut App, id: String) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            let Some(folder) = pick_export_folder("Export skill to folder").await else {
                return Ok(None);
            };
            export_one(locations.as_ref(), &id, &folder, &projects)
                .map(|path| Some(SkillExport::One(path)))
        },
        Msg::SkillsExported,
    )
}

/// Exports the visible skills or agents into a folder the user picks.
pub(super) fn export_skills(app: &mut App, ids: Vec<String>) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            let Some(folder) = pick_export_folder("Export skills to folder").await else {
                return Ok(None);
            };
            export_many(locations.as_ref(), &ids, &folder, &projects)
                .map(|result| Some(SkillExport::Many(result)))
        },
        Msg::SkillsExported,
    )
}

/// Opens a listed skill or agent file in the default editor.
pub(super) fn open_skill(app: &mut App, id: String) -> Task<Msg> {
    let Some((locations, projects)) = begin(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move { crate::skills_service::open_skill(locations.as_ref(), &id, &projects) },
        Msg::SkillOpened,
    )
}

/// Records the result of opening a skill file in the Skills tab.
pub(super) fn skill_opened(app: &mut App, result: Result<(), String>) {
    app.panel.skills.busy = false;
    match result {
        Ok(()) => app.panel.skills.message = Some("Opened skill file.".into()),
        Err(error) => app.panel.skills.error = Some(error),
    }
}

async fn pick_export_folder(title: &str) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .pick_folder()
        .await
        .map(|folder| folder.path().to_path_buf())
}

/// The export finished: a sentence about what was written, or why it failed. A cancelled picker changes nothing.
pub(super) fn skills_exported(app: &mut App, result: Result<Option<SkillExport>, String>) {
    let state = &mut app.panel.skills;
    state.busy = false;
    match result {
        Ok(Some(SkillExport::One(path))) => {
            state.message = Some(format!("Export complete: {}", path.display()));
        }
        Ok(Some(SkillExport::Many(summary))) => state.message = Some(export_summary(&summary)),
        Ok(None) => {}
        Err(error) => state.error = Some(error),
    }
}

/// Copies a skill's folder path to the clipboard.
pub(super) fn copy_path(app: &mut App, path: String) -> Task<Msg> {
    app.panel.skills.message = Some("Copied".into());
    super::clips::copied(app, path)
}
