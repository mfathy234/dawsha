//! The folder for new sessions: the system folder picker and the recent folders list.

use super::{change_settings, App, Msg, SettingsSection};
use crate::settings::Settings;
use dawsha_workspace::SetupInspection;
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
    // A start that waits for its account was meant for the folder before.
    if matches!(app.sidebar.menu, Some(super::sidebar::Menu::Start(..))) {
        app.sidebar.menu = None;
    }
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
    let setup = refresh_setup(app);
    if app.layout == crate::app::Layout::Files || app.files.pending_open.is_some() {
        app.files.set_folder(Some(clean));
        let listing = super::files::files_update(app, crate::files_ui::FilesMsg::Refresh);
        return Task::batch([setup, listing]);
    }
    setup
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
        settings.sidebar.add_folder(&clean);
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

/// The reads Settings runs beside the window, and what makes a late answer stale.
#[derive(Default)]
pub struct SettingsChecks {
    /// Counts setup reads and resets: only the newest read is taken.
    setup: u64,
    /// The folder being read now.
    setup_pending: Option<String>,
    /// The folder whose setup is on screen.
    setup_loaded: Option<String>,
    /// Raised by every other write of `bridge`.
    pub(super) bridge: u64,
    /// Raised by every other write of `cli_on_path`.
    pub(super) cli: u64,
}

impl SettingsChecks {
    /// Whether the folder's setup has not arrived yet: its local-files box must be neither edited nor saved.
    pub(super) fn reading_setup(&self) -> bool {
        self.setup_pending.is_some()
    }
}

/// An answer of one of those reads.
#[derive(Debug, Clone)]
pub enum Checked {
    Setup(u64, String, Result<SetupInspection, String>),
    Bridge(u64, Option<dawsha_status::BridgeStatus>),
    CliOnPath(u64, Option<bool>),
}

/// Forgets what Settings showed of the last folder and reads the new one if its section is open.
pub(super) fn refresh_setup(app: &mut App) -> Task<Msg> {
    reset_setup(app);
    load_setup(app)
}

fn reset_setup(app: &mut App) {
    app.checks.setup += 1;
    app.checks.setup_pending = None;
    app.checks.setup_loaded = None;
    app.setup_patterns_editor = iced::widget::text_editor::Content::new();
    app.setup_commands.clear();
    app.setup_note.clear();
    let saved = app.settings.folder.as_ref();
    let saved = saved.and_then(|folder| app.settings.worktree_setup.get(folder));
    app.setup_command_editor =
        iced::widget::text_editor::Content::with_text(saved.map_or("", String::as_str));
}

/// Reads the folder's local-file rules and setup command suggestions, only while their section shows.
fn load_setup(app: &mut App) -> Task<Msg> {
    let shown = app.show_settings && app.settings_section == SettingsSection::ProjectSetup;
    let Some(folder) = app.settings.folder.clone().filter(|_| shown) else {
        return Task::none();
    };
    let checks = &app.checks;
    if checks.setup_loaded.as_ref() == Some(&folder)
        || checks.setup_pending.as_ref() == Some(&folder)
    {
        return Task::none();
    }
    if checks.setup_loaded.is_some() || checks.setup_pending.is_some() {
        reset_setup(app);
    }
    app.checks.setup += 1;
    app.checks.setup_pending = Some(folder.clone());
    let request = app.checks.setup;
    let read = folder.clone();
    crate::work::perform(
        async move {
            dawsha_workspace::inspect_worktree_setup(
                &mut dawsha_workspace::MainCheckouts::new(),
                &read,
                std::time::Instant::now(),
            )
        },
        move |result| Msg::SettingsChecked(Checked::Setup(request, folder, result)),
    )
}

/// What the section just shown needs read.
pub(super) fn section_checks(app: &mut App) -> Task<Msg> {
    if !app.show_settings {
        return Task::none();
    }
    let path = if app.settings_section == SettingsSection::General {
        app.checks.cli += 1;
        let request = app.checks.cli;
        crate::work::perform(async { crate::cli_path::read() }, move |on| {
            Msg::SettingsChecked(Checked::CliOnPath(request, on))
        })
    } else {
        Task::none()
    };
    Task::batch([path, load_setup(app)])
}

/// Reads whether the status bridge is installed; the pane menu asks too, so it is read on every open.
pub(super) fn read_bridge(app: &mut App) -> Task<Msg> {
    app.checks.bridge += 1;
    let request = app.checks.bridge;
    crate::work::perform(
        async { crate::bridge::locations().map(|at| dawsha_status::bridge_status(&at)) },
        move |status| Msg::SettingsChecked(Checked::Bridge(request, status)),
    )
}

/// Takes an answer unless something newer replaced what it was asked about.
pub(super) fn checked(app: &mut App, answer: Checked) {
    match answer {
        Checked::Bridge(request, status) if request == app.checks.bridge => app.bridge = status,
        Checked::CliOnPath(request, on) if request == app.checks.cli => app.cli_on_path = on,
        Checked::Setup(request, folder, result)
            if request == app.checks.setup
                && app.settings.folder.as_deref() == Some(folder.as_str()) =>
        {
            app.checks.setup_pending = None;
            app.checks.setup_loaded = Some(folder);
            match result {
                Ok(found) => {
                    let patterns = if found.exists {
                        found.patterns
                    } else {
                        found.suggestions.join("\n")
                    };
                    app.setup_patterns_editor =
                        iced::widget::text_editor::Content::with_text(&patterns);
                    app.setup_commands = found.commands;
                    app.setup_note.clear();
                }
                Err(error) => app.setup_note = error,
            }
        }
        // The folder changed while it was read: the box holds nothing, so it stays unsavable until read again.
        Checked::Setup(request, ..) if request == app.checks.setup => {
            app.checks.setup_pending = Some(String::new());
        }
        _ => {}
    }
}
