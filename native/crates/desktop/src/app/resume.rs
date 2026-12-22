//! The Resume menu's work: listing saved sessions for the folder, and starting one in a new pane.

use super::launch::start_with;
use super::{App, Msg, RESUME_LIMIT};
use dawsha_agents::scan::{resume_args, Agent, Resumable};
use iced::Task;

/// Resumes a saved session in a new pane.
pub(super) fn resume(app: &mut App, session: &Resumable) {
    app.show_resume = false;
    let index = match session.agent {
        Agent::Claude => 1,
        Agent::Codex => 2,
        Agent::Agy => 3,
    };
    start_with(app, index, resume_args(session.agent, &session.id));
}

/// Lists the sessions saved for the current folder, off the window's thread.
pub(super) fn load_resumable(folder: Option<String>) -> Task<Msg> {
    let request_folder = folder.clone();
    Task::perform(
        async move {
            let Some(folder) = folder else {
                return Vec::new();
            };
            let mut all = Vec::new();
            if let Some(dir) = dawsha_agents::scan::claude_projects_dir() {
                all.extend(dawsha_agents::scan::claude_sessions(
                    &dir,
                    &folder,
                    RESUME_LIMIT,
                ));
            }
            if let Some(home) = dawsha_agents::scan::codex_home() {
                all.extend(dawsha_agents::scan::codex_sessions(
                    &home,
                    &folder,
                    RESUME_LIMIT,
                ));
            }
            all.sort_by_key(|s| std::cmp::Reverse(s.modified));
            all.truncate(RESUME_LIMIT);
            all
        },
        move |sessions| Msg::ResumeList(request_folder, sessions),
    )
}
