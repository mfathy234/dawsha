//! Full access and session presets: the questions they ask, and starting what a preset describes.

use super::{change_settings, App, Msg};
use crate::pane::Kind;
use crate::settings_start::{preset_name_problem, SessionPreset, MAX_PRESETS, PRESET_PROMPT_MAX};
use crate::worktree_launch::{create_worktree, short_id};
use iced::Task;
use std::time::SystemTime;

/// The open dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresetDialog {
    /// Whether this agent may start without its permission questions.
    FullAccess(Kind),
    /// A new preset being filled in.
    Save {
        draft: SessionPreset,
        error: Option<String>,
    },
    /// A new name for the preset with this id.
    Rename {
        id: String,
        name: String,
        error: Option<String>,
    },
    /// Whether to delete the preset with this id.
    Delete(String),
}

#[derive(Debug, Clone)]
pub enum PresetMsg {
    /// Turn full access on (it asks first) or off.
    FullAccess(Kind, bool),
    AskSave,
    AskRename(String),
    AskDelete(String),
    Name(String),
    Project(String),
    Agent(Kind),
    Worktree(bool),
    Prompt(String),
    Confirm,
    Cancel,
    Start(String),
    /// The preset's worktree was made, or why not.
    Made(String, Result<String, String>),
}

pub(super) fn apply(app: &mut App, message: PresetMsg) -> Task<Msg> {
    match message {
        PresetMsg::FullAccess(kind, false) => {
            change_settings(app, |s| s.full_access.set(kind, false));
        }
        PresetMsg::FullAccess(kind, true) => {
            app.preset_dialog = Some(PresetDialog::FullAccess(kind))
        }
        PresetMsg::AskSave => ask_save(app),
        PresetMsg::AskRename(id) => {
            if let Some(preset) = find(app, &id) {
                let name = preset.name.clone();
                app.preset_dialog = Some(PresetDialog::Rename {
                    id,
                    name,
                    error: None,
                });
            }
        }
        PresetMsg::AskDelete(id) => {
            if find(app, &id).is_some() {
                app.preset_dialog = Some(PresetDialog::Delete(id));
            }
        }
        PresetMsg::Name(text) => match &mut app.preset_dialog {
            Some(PresetDialog::Save { draft, error }) => {
                draft.name = text;
                *error = None;
            }
            Some(PresetDialog::Rename { name, error, .. }) => {
                *name = text;
                *error = None;
            }
            _ => {}
        },
        PresetMsg::Project(id) => edit(app, |draft| draft.project_id = id),
        PresetMsg::Agent(kind) => edit(app, |draft| draft.agent = kind),
        PresetMsg::Worktree(on) => edit(app, |draft| draft.worktree = on),
        PresetMsg::Prompt(text) => edit(app, |draft| {
            draft.prompt = text.chars().take(PRESET_PROMPT_MAX).collect();
        }),
        PresetMsg::Confirm => confirm(app),
        PresetMsg::Cancel => app.preset_dialog = None,
        PresetMsg::Start(id) => return start(app, &id),
        PresetMsg::Made(id, Ok(path)) => {
            if let Some(preset) = find(app, &id).cloned() {
                if let Some(folder) = folder_of(app, &preset.project_id) {
                    open(app, &preset, &folder, Some(path));
                }
            }
        }
        PresetMsg::Made(_, Err(error)) => app.status = error,
    }
    Task::none()
}

fn find<'a>(app: &'a App, id: &str) -> Option<&'a SessionPreset> {
    app.settings.presets.iter().find(|p| p.id == id)
}

fn folder_of(app: &App, project: &str) -> Option<String> {
    let projects = &app.settings.sidebar.projects;
    projects
        .iter()
        .find(|p| p.id == project)
        .map(|p| p.folder.clone())
}

fn edit(app: &mut App, change: impl FnOnce(&mut SessionPreset)) {
    if let Some(PresetDialog::Save { draft, error }) = &mut app.preset_dialog {
        change(draft);
        *error = None;
    }
}

/// Filled in from where the person is: the current folder's project and the session in view.
fn ask_save(app: &mut App) {
    app.show_new = false;
    let projects = &app.settings.sidebar.projects;
    let current = app.settings.folder.as_deref();
    let project = current
        .and_then(|folder| {
            projects
                .iter()
                .find(|p| crate::recent::same(&p.folder, folder))
        })
        .or_else(|| projects.first());
    let Some(project) = project else {
        app.status = "Add a project first, then save a preset for it.".into();
        return;
    };
    if app.settings.presets.len() >= MAX_PRESETS {
        app.status = format!("At most {MAX_PRESETS} presets can be saved.");
        return;
    }
    let agent = app
        .panes
        .get(app.focused)
        .map_or(Kind::Claude, |pane| pane.kind);
    app.preset_dialog = Some(PresetDialog::Save {
        draft: SessionPreset {
            id: String::new(),
            name: String::new(),
            agent,
            project_id: project.id.clone(),
            worktree: app.worktree_launch,
            prompt: String::new(),
        },
        error: None,
    });
}

/// "Save as preset…" of the New session dialog, filled in from what is picked there.
pub(super) fn ask_save_of(
    app: &mut App,
    project: &crate::frame::project::Project,
    agent: Kind,
    worktree: bool,
) {
    if app.settings.presets.len() >= MAX_PRESETS {
        app.status = format!("At most {MAX_PRESETS} presets can be saved.");
        return;
    }
    if !app
        .settings
        .sidebar
        .projects
        .iter()
        .any(|p| p.id == project.id)
    {
        change_settings(app, |s| s.sidebar.projects.push(project.clone()));
    }
    app.preset_dialog = Some(PresetDialog::Save {
        draft: SessionPreset {
            id: String::new(),
            name: String::new(),
            agent,
            project_id: project.id.clone(),
            worktree,
            prompt: String::new(),
        },
        error: None,
    });
}

fn new_id(presets: &[SessionPreset]) -> String {
    let now = std::time::UNIX_EPOCH
        .elapsed()
        .map_or(0, |since| since.as_millis());
    (0..)
        .map(|n| format!("preset-{now}-{n}"))
        .find(|id| presets.iter().all(|p| &p.id != id))
        .unwrap_or_default()
}

fn confirm(app: &mut App) {
    let Some(dialog) = app.preset_dialog.take() else {
        return;
    };
    let presets = &app.settings.presets;
    match dialog {
        PresetDialog::FullAccess(kind) => {
            change_settings(app, |s| s.full_access.set(kind, true));
        }
        PresetDialog::Save { mut draft, .. } => {
            if let Some(problem) = preset_name_problem(&draft.name, presets, None) {
                app.preset_dialog = Some(PresetDialog::Save {
                    draft,
                    error: Some(problem),
                });
                return;
            }
            draft.id = new_id(presets);
            draft.name = draft.name.trim().to_string();
            draft.prompt = draft.prompt.trim().to_string();
            change_settings(app, |s| s.presets.push(draft));
        }
        PresetDialog::Rename { id, name, .. } => {
            if let Some(problem) = preset_name_problem(&name, presets, Some(&id)) {
                app.preset_dialog = Some(PresetDialog::Rename {
                    id,
                    name,
                    error: Some(problem),
                });
                return;
            }
            change_settings(app, |s| {
                if let Some(preset) = s.presets.iter_mut().find(|p| p.id == id) {
                    preset.name = name.trim().to_string();
                }
            });
        }
        PresetDialog::Delete(id) => change_settings(app, |s| s.presets.retain(|p| p.id != id)),
    }
}

/// Starts what the preset describes: in a new worktree when it asks for one, with its first prompt.
fn start(app: &mut App, id: &str) -> Task<Msg> {
    app.show_new = false;
    let Some(preset) = find(app, id).cloned() else {
        return Task::none();
    };
    let Some(folder) = folder_of(app, &preset.project_id) else {
        app.status = format!(
            "The project of the preset {} no longer exists.",
            preset.name
        );
        return Task::none();
    };
    if !dawsha_core::local_path::is_local(std::path::Path::new(&folder)) {
        app.status = "The project folder is not usable.".into();
        return Task::none();
    }
    let folder = match super::resume::checked_folder(&folder) {
        Ok(folder) => folder,
        Err(error) => {
            app.status = error;
            return Task::none();
        }
    };
    if !preset.worktree {
        open(app, &preset, &folder, None);
        return Task::none();
    }
    let short = short_id(SystemTime::now());
    let id = preset.id;
    crate::work::perform(
        async move { create_worktree(&folder, &short, None).map(|made| made.path) },
        move |result| Msg::Preset(PresetMsg::Made(id, result)),
    )
}

fn open(app: &mut App, preset: &SessionPreset, folder: &str, worktree: Option<String>) {
    let Some(index) = super::LAUNCHERS
        .iter()
        .position(|(kind, _, _)| *kind == preset.agent)
    else {
        return;
    };
    let prompt = Some(preset.prompt.clone()).filter(|p| !p.trim().is_empty());
    match worktree {
        Some(path) => super::worktree_flow::launch_in_worktree(app, index, folder, path, prompt),
        None => super::worktree_flow::start_agent(app, index, folder.to_string(), prompt),
    }
}
