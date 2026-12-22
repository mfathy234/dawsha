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
    Task::perform(dialog.pick_folder(), |picked| {
        Msg::Picked(picked.map(|f| f.path().display().to_string()))
    })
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
    change_settings(app, |s| {
        s.recent_folders =
            crate::recent::push(&s.recent_folders, &clean, crate::settings::RECENT_CAP);
        s.folder = Some(clean.clone());
    });
    refresh_setup(app);
    let check = check_repository(app);
    if app.layout == crate::app::Layout::Files || app.files.pending_open.is_some() {
        app.files.set_folder(Some(clean));
        let listing = super::files::files_update(app, crate::files_ui::FilesMsg::Refresh);
        return iced::Task::batch([check, listing]);
    }
    check
}

/// Checks the selected folder through the worktree cleanup reader without blocking the window.
pub(super) fn check_repository(app: &mut App) -> iced::Task<Msg> {
    let Some(folder) = app.settings.folder.clone() else {
        app.plain_folder_notice = None;
        return iced::Task::none();
    };
    app.plain_folder_notice = None;
    let request_folder = folder.clone();
    iced::Task::perform(
        async move {
            dawsha_workspace::list_cleanup(&folder, &[], &dawsha_workspace::ListOptions::default())
                .is_ok()
        },
        move |is_repository| Msg::FolderRepositoryChecked {
            folder: request_folder,
            is_repository,
        },
    )
}

/// Reads the selected folder's local-file rules and setup command suggestions for Settings.
pub(super) fn refresh_setup(app: &mut App) {
    let Some(folder) = app.settings.folder.clone() else {
        app.setup_patterns_editor = iced::widget::text_editor::Content::new();
        app.setup_commands.clear();
        app.setup_command_editor = iced::widget::text_editor::Content::new();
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
        }
        Err(error) => {
            app.setup_patterns_editor = iced::widget::text_editor::Content::new();
            app.setup_commands.clear();
            app.status = error;
        }
    }
}
