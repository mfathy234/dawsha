//! The Resume menu's work: listing saved sessions for the folder, and starting one in a new pane.

use super::launch::spawn_launcher;
use super::{App, Msg, RESUME_LIMIT};
use dawsha_agents::scan::{resume_args, Agent, Resumable};
use iced::Task;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const REFRESH_EVERY: Duration = Duration::from_secs(3);

/// A saved session together with the project folder it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeEntry {
    /// The project folder used to find and resume this session.
    pub folder: String,
    /// The saved agent session.
    pub session: Resumable,
}

/// Resumes a saved session in a new pane.
pub(super) fn resume(app: &mut App, entry: &ResumeEntry) -> Task<Msg> {
    if let Some(task) = super::resume_picker::focus_open(app, &entry.session.id) {
        return task;
    }
    // Only the call that asked to replace a pane marks it again.
    app.resume_ui.replacing = None;
    let entry = entry.clone();
    app.resume_check_request = app.resume_check_request.saturating_add(1);
    let request = app.resume_check_request;
    crate::work::perform(
        async move {
            let result = checked_folder(&entry.folder);
            (entry, result)
        },
        move |(entry, result)| Msg::ResumeChecked {
            request,
            entry,
            result,
        },
    )
}

/// Resolves a saved project folder and returns the plain path to launch, or a user-readable error.
pub fn checked_folder(folder: &str) -> Result<String, String> {
    if !dawsha_core::local_path::stays_local(std::path::Path::new(folder)) {
        return Err(format!("Network folders are not opened: {folder}"));
    }
    let path = std::fs::canonicalize(folder)
        .map_err(|_| format!("Project folder is missing: {folder}"))?;
    if !path.is_dir() {
        return Err(format!("Project folder is missing: {folder}"));
    }
    Ok(plain_path(path.to_string_lossy().as_ref()))
}

fn plain_path(path: &str) -> String {
    if let Some(unc) = path.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{unc}");
    }
    path.strip_prefix("\\\\?\\").unwrap_or(path).to_string()
}

pub(super) fn resume_checked(
    app: &mut App,
    request: u64,
    entry: ResumeEntry,
    folder: Result<String, String>,
) {
    if request != app.resume_check_request {
        return;
    }
    let Ok(folder) = folder else {
        if let Err(error) = folder {
            app.status = error;
        }
        return;
    };
    app.show_resume = false;
    let place = super::resume_picker::close_replaced(app);
    let index = match entry.session.agent {
        Agent::Claude => 1,
        Agent::Codex => 2,
        Agent::Agy => 3,
    };
    let command = spawn_launcher(
        app,
        index,
        resume_args(entry.session.agent, &entry.session.id),
        folder,
    );
    super::resume_picker::keep_place(app, place, command);
}

/// Lists the sessions saved for the current folder, off the window's thread.
pub(super) fn load_resumable(folders: Vec<String>, request: u64) -> Task<Msg> {
    crate::work::perform(
        async move { scan(&folders) },
        move |(entries, stamps, missing)| Msg::ResumeList {
            request,
            entries,
            stamps,
            missing,
        },
    )
}

/// The saved sessions of these folders, newest first, with the folders' stamps and the missing ones.
pub(super) fn scan(folders: &[String]) -> (Vec<ResumeEntry>, HashMap<String, u64>, Vec<String>) {
    let mut all = Vec::new();
    let mut missing = Vec::new();
    let stamps = project_stamps(folders);
    for folder in folders {
        if checked_folder(folder).is_err() {
            missing.push(folder.clone());
            continue;
        }
        let mut sessions = Vec::new();
        if let Some(dir) = dawsha_agents::scan::claude_projects_dir() {
            sessions.extend(dawsha_agents::scan::claude_sessions(
                &dir,
                folder,
                RESUME_LIMIT,
            ));
        }
        if let Some(home) = dawsha_agents::scan::codex_home() {
            sessions.extend(dawsha_agents::scan::codex_sessions(
                &home,
                folder,
                RESUME_LIMIT,
            ));
        }
        if let Some(home) = dawsha_agents::scan::agy_home() {
            sessions.extend(dawsha_agents::scan::agy_sessions(
                &home,
                folder,
                RESUME_LIMIT,
            ));
        }
        all.extend(sessions.into_iter().map(|session| ResumeEntry {
            folder: folder.clone(),
            session,
        }));
    }
    all.sort_by_key(|entry| std::cmp::Reverse(entry.session.modified));
    all.truncate(RESUME_LIMIT * 10);
    (all, stamps, missing)
}

fn project_stamps(folders: &[String]) -> HashMap<String, u64> {
    let Some(homes) = dawsha_sessions::SessionHomes::from_env() else {
        return HashMap::new();
    };
    let projects = folders
        .iter()
        .map(|folder| dawsha_sessions::Project {
            id: folder.clone(),
            name: crate::recent::label(folder),
            folder: folder.clone(),
        })
        .collect::<Vec<_>>();
    dawsha_sessions::watch::folder_stamps(&projects, &homes)
}

fn folders(app: &App) -> Vec<String> {
    let mut folders = app.settings.recent_folders.clone();
    if let Some(current) = app.settings.folder.as_ref() {
        if !folders
            .iter()
            .any(|folder| crate::recent::same(folder, current))
        {
            folders.insert(0, current.clone());
        }
    }
    folders
}

/// Returns the one missing-folder note shown for a project choice, or a count when all projects are shown.
pub fn missing_project_notice(missing: &[String], selected: Option<&str>) -> Option<String> {
    match selected {
        Some(selected) => missing
            .iter()
            .find(|folder| crate::recent::same(folder, selected))
            .map(|folder| format!("Project folder is missing: {folder}")),
        None if missing.is_empty() => None,
        None if missing.len() == 1 => Some(format!("Project folder is missing: {}", missing[0])),
        None => Some(format!("{} project folders are missing.", missing.len())),
    }
}

/// Starts a fresh listing of every recent project and tags it so older answers are ignored.
pub(super) fn refresh(app: &mut App) -> Task<Msg> {
    app.resume_request = app.resume_request.saturating_add(1);
    app.resume_loading = true;
    super::chat_memory::ensure_read(app);
    load_resumable(folders(app), app.resume_request)
}

/// Applies a completed watcher check and scans only changed project folders.
pub(super) fn probed(
    app: &mut App,
    request: u64,
    stamps: HashMap<String, u64>,
    missing: Vec<String>,
) -> Task<Msg> {
    if request != app.resume_request || !app.show_resume {
        return Task::none();
    }
    let current = folders(app);
    let changed = current
        .iter()
        .filter(|folder| {
            let current_stamp = stamps
                .iter()
                .find(|(key, _)| crate::recent::same(key, folder))
                .map(|(_, stamp)| stamp);
            let previous_stamp = app
                .resume_stamps
                .iter()
                .find(|(key, _)| crate::recent::same(key, folder))
                .map(|(_, stamp)| stamp);
            current_stamp != previous_stamp
        })
        .cloned()
        .collect::<Vec<_>>();
    if let Some(entries) = app.resumable.as_mut() {
        entries.retain(|entry| {
            current
                .iter()
                .any(|folder| crate::recent::same(folder, &entry.folder))
        });
    }
    app.resume_missing = missing;
    if changed.is_empty() {
        app.resume_stamps = stamps;
        app.resume_loading = false;
        app.resume_loaded_at = Some(Instant::now());
        return Task::none();
    }
    app.resume_stamps = stamps;
    load_resumable(changed, request)
}

/// Refreshes an open Resume picker every three seconds, like Electron's session subscriptions.
pub(super) fn refresh_due(app: &mut App, now: Instant) -> Task<Msg> {
    if app.show_resume
        && !app.resume_loading
        && app
            .resume_loaded_at
            .is_none_or(|loaded| now.duration_since(loaded) >= REFRESH_EVERY)
    {
        if !app.resume_watcher_ready {
            refresh(app)
        } else {
            app.resume_request = app.resume_request.saturating_add(1);
            app.resume_loading = true;
            let request = app.resume_request;
            let projects = folders(app);
            crate::work::perform(
                async move {
                    let missing = projects
                        .iter()
                        .filter(|folder| checked_folder(folder).is_err())
                        .cloned()
                        .collect::<Vec<_>>();
                    (project_stamps(&projects), missing)
                },
                move |(stamps, missing)| Msg::ResumeProbed {
                    request,
                    stamps,
                    missing,
                },
            )
        }
    } else {
        Task::none()
    }
}
