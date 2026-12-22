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

pub(super) fn use_folder(app: &mut App, folder: &str) {
    app.show_folders = false;
    let Some(clean) = crate::recent::clean(folder) else {
        return;
    };
    if !std::path::Path::new(&clean).is_dir() {
        app.status = format!("The folder {clean} does not exist.");
        app.settings = Settings {
            recent_folders: crate::recent::remove(&app.settings.recent_folders, &clean),
            ..app.settings.clone()
        };
        return;
    }
    change_settings(app, |s| {
        s.recent_folders =
            crate::recent::push(&s.recent_folders, &clean, crate::settings::RECENT_CAP);
        s.folder = Some(clean.clone());
    });
    let tool = &mut app.delivery.pr_tool;
    if tool.folder != clean && !(tool.typed && !(tool.title.is_empty() && tool.body.is_empty())) {
        tool.reset("");
        tool.open = false;
    }
    refresh_setup(app);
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
