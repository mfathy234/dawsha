//! The Resume menu's work: listing saved sessions for the folder, and starting one in a new pane.

use super::launch::spawn_launcher;
use super::{App, Msg, RESUME_LIMIT};
use dawsha_agents::scan::{resume_args, Agent, Resumable};
use iced::Task;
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
    let entry = entry.clone();
    app.resume_check_request = app.resume_check_request.saturating_add(1);
    let request = app.resume_check_request;
    Task::perform(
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
    let index = match entry.session.agent {
        Agent::Claude => 1,
        Agent::Codex => 2,
        Agent::Agy => 3,
    };
    spawn_launcher(
        app,
        index,
        resume_args(entry.session.agent, &entry.session.id),
        folder,
    );
}

/// Lists the sessions saved for the current folder, off the window's thread.
pub(super) fn load_resumable(folders: Vec<String>, request: u64) -> Task<Msg> {
    Task::perform(
        async move {
            let mut all = Vec::new();
            for folder in folders {
                let mut sessions = Vec::new();
                if let Some(dir) = dawsha_agents::scan::claude_projects_dir() {
                    sessions.extend(dawsha_agents::scan::claude_sessions(
                        &dir,
                        &folder,
                        RESUME_LIMIT,
                    ));
                }
                if let Some(home) = dawsha_agents::scan::codex_home() {
                    sessions.extend(dawsha_agents::scan::codex_sessions(
                        &home,
                        &folder,
                        RESUME_LIMIT,
                    ));
                }
                if let Some(home) = dawsha_agents::scan::agy_home() {
                    sessions.extend(dawsha_agents::scan::agy_sessions(
                        &home,
                        &folder,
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
            all
        },
        move |entries| Msg::ResumeList { request, entries },
    )
}

/// Starts a fresh listing of every recent project and tags it so older answers are ignored.
pub(super) fn refresh(app: &mut App) -> Task<Msg> {
    app.resume_request = app.resume_request.saturating_add(1);
    app.resume_loading = true;
    let mut folders = app.settings.recent_folders.clone();
    if let Some(current) = app.settings.folder.as_ref() {
        if !folders
            .iter()
            .any(|folder| crate::recent::same(folder, current))
        {
            folders.insert(0, current.clone());
        }
    }
    load_resumable(folders, app.resume_request)
}

/// Refreshes an open Resume picker every three seconds, like Electron's session subscriptions.
pub(super) fn refresh_due(app: &mut App, now: Instant) -> Task<Msg> {
    if app.show_resume
        && !app.resume_loading
        && app
            .resume_loaded_at
            .is_none_or(|loaded| now.duration_since(loaded) >= REFRESH_EVERY)
    {
        refresh(app)
    } else {
        Task::none()
    }
}
