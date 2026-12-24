//! The project pictures, looked for in the background as soon as a project is known.

use super::{App, Msg};
use crate::home_data::detect_icon_paths;
use crate::project_picture::Picture;
use iced::Task;
use std::collections::HashMap;

/// Starts one read for the folders whose picture was never looked for, unless one is running.
pub(super) fn follow(app: &mut App) -> Task<Msg> {
    if app.home.icons_busy {
        return Task::none();
    }
    let known = &app.home.icon_paths;
    let projects = app.settings.sidebar.projects.iter().map(|p| &p.folder);
    let mut folders: Vec<String> = app
        .settings
        .recent_folders
        .iter()
        .chain(projects)
        .chain(app.settings.folder.as_ref())
        .filter(|folder| !known.contains_key(folder.as_str()))
        .cloned()
        .collect();
    if folders.is_empty() {
        return Task::none();
    }
    folders.sort_unstable();
    folders.dedup();
    app.home.icons_busy = true;
    let selected = app.settings.project_icons.clone();
    crate::work::perform(
        async move {
            crate::home_limits::remember_installed(&std::env::var_os("PATH").unwrap_or_default());
            detect_icon_paths(&folders, &selected)
        },
        Msg::IconsRead,
    )
}

/// A read finished. A picture chosen while it ran wins.
pub(super) fn read(app: &mut App, found: HashMap<String, Option<Picture>>) {
    app.home.icons_busy = false;
    for (folder, path) in found {
        app.home.icon_paths.entry(folder).or_insert(path);
    }
}
