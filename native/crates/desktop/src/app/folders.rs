//! The folder for new sessions: the system folder picker and the recent folders list.

use super::{change_settings, App, Msg};
use crate::settings::Settings;
use iced::Task;

pub(super) fn pick_folder(start: Option<String>) -> Task<Msg> {
    let dialog = rfd::AsyncFileDialog::new().set_title("Folder for new sessions");
    let dialog = match start {
        Some(dir) => dialog.set_directory(dir),
        None => dialog,
    };
    crate::work::perform(dialog.pick_folder(), |picked| {
        Msg::Picked(picked.map(|f| f.path().display().to_string()))
    })
}

/// Uses the folder the picker gave; a project seen for the first time opens its rename question.
pub(super) fn picked(app: &mut App, folder: String) -> Task<Msg> {
    let known = |app: &App, clean: &str| {
        super::sidebar::projects(app)
            .into_iter()
            .find(|p| crate::recent::same(&p.folder, clean))
    };
    let new = crate::recent::clean(&folder).filter(|clean| known(app, clean).is_none());
    let opened = super::update(app, Msg::UseFolder(folder));
    let added = new.and_then(|clean| {
        let saved = app.settings.sidebar.projects.iter();
        let mut saved = saved.filter(|p| crate::recent::same(&p.folder, &clean));
        saved.next().map(|p| (p.id.clone(), p.name.clone()))
    });
    let Some(project) = added.filter(|_| !app.show_settings) else {
        return opened;
    };
    app.sidebar.rename = Some(project);
    let id = super::sidebar::RENAME_ID;
    Task::batch([
        opened,
        iced::widget::operation::focus(id),
        iced::widget::operation::select_all(id),
    ])
}

pub(super) fn use_folder(app: &mut App, folder: &str) -> iced::Task<Msg> {
    app.show_folders = false;
    let Some(clean) = crate::recent::clean(folder) else {
        return iced::Task::none();
    };
    if !std::path::Path::new(&clean).is_dir() {
        app.status = format!("The folder {clean} does not exist.");
        app.settings = Settings {
            recent_folders: crate::recent::remove(&app.settings.recent_folders, &clean),
            ..app.settings.clone()
        };
        return iced::Task::none();
    }
    if app.instructions.editing.is_some()
        && app.instructions.editing_folder.as_deref() != Some(clean.as_str())
    {
        if crate::instruction_files::is_dirty(&app.instructions) {
            app.instructions.pending_folder = Some(clean);
            app.instructions.pending_open = None;
            app.instructions.pending_reload = false;
            app.instructions.confirm_discard = true;
            return iced::Task::none();
        }
        app.instructions.editing = None;
        app.instructions.editing_folder = None;
        app.instructions.opening = None;
        app.instructions.original.clear();
        app.instructions.stamp = None;
        app.instructions.editor = iced::widget::text_editor::Content::new();
    }
    change_settings(app, |s| {
        s.recent_folders =
            crate::recent::push(&s.recent_folders, &clean, crate::settings::RECENT_CAP);
        s.folder = Some(clean.clone());
        s.sidebar.add_folder(&clean);
    });
    let tool = &mut app.delivery.pr_tool;
    if tool.folder != clean && !(tool.typed && !(tool.title.is_empty() && tool.body.is_empty())) {
        tool.reset("");
        tool.open = false;
    }
    refresh_setup(app);
    if app.layout == crate::app::Layout::Files || app.files.pending_open.is_some() {
        app.files.set_folder(Some(clean));
        let listing = super::files::files_update(app, crate::files_ui::FilesMsg::Refresh);
        return listing;
    }
    iced::Task::none()
}

pub(super) fn add_project(app: &mut App, folder: &str, name: Option<&str>) {
    let Some(clean) = crate::recent::clean(folder) else {
        app.status = "The project folder is unavailable.".into();
        return;
    };
    if !std::path::Path::new(&clean).is_dir() {
        app.status = format!("{clean}: the folder is unavailable.");
        return;
    }
    let project_name = name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let project_name = match project_name {
        Some(value) => value,
        None => match std::path::Path::new(&clean)
            .file_name()
            .and_then(|value| value.to_str())
        {
            Some(value) => value.to_owned(),
            None => clean.clone(),
        },
    };
    let duplicate = app.settings.recent_folders.iter().any(|saved| {
        crate::recent::same(saved, &clean)
            || project_name_for(&app.settings.project_names, saved)
                .eq_ignore_ascii_case(&project_name)
    });
    if duplicate {
        app.status = format!(
            "A project named '{}' already exists. Use dawsha add <path> --name <name>.",
            project_name.to_lowercase()
        );
        return;
    }
    change_settings(app, |settings| {
        settings.recent_folders = crate::recent::push(
            &settings.recent_folders,
            &clean,
            crate::settings::RECENT_CAP,
        );
        if project_name != crate::recent::label(&clean) {
            settings.project_names.insert(clean.clone(), project_name);
        }
    });
}

fn project_name_for(names: &std::collections::BTreeMap<String, String>, folder: &str) -> String {
    match names
        .iter()
        .find(|(saved, _)| crate::recent::same(saved, folder))
    {
        Some((_, name)) => name.clone(),
        None => crate::recent::label(folder),
    }
}

/// Reads the selected folder's local-file rules and setup command suggestions for Settings.
pub(super) fn refresh_setup(app: &mut App) {
    let Some(folder) = app.settings.folder.clone() else {
        app.setup_patterns_editor = iced::widget::text_editor::Content::new();
        app.setup_commands.clear();
        app.setup_command_editor = iced::widget::text_editor::Content::new();
        app.setup_note.clear();
        return;
    };
    app.setup_command_editor = iced::widget::text_editor::Content::with_text(
        app.settings
            .worktree_setup
            .get(&folder)
            .map_or("", String::as_str),
    );
    match dawsha_workspace::inspect_worktree_setup(
        &mut app.setup_checkouts,
        &folder,
        std::time::Instant::now(),
    ) {
        Ok(found) => {
            let patterns = if found.exists {
                found.patterns
            } else {
                found.suggestions.join("\n")
            };
            app.setup_patterns_editor = iced::widget::text_editor::Content::with_text(&patterns);
            app.setup_commands = found.commands;
            app.setup_note.clear();
        }
        Err(error) => {
            app.setup_patterns_editor = iced::widget::text_editor::Content::new();
            app.setup_commands.clear();
            app.setup_note = error;
        }
    }
}
