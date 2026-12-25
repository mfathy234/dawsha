//! Session listing, resume verification and supervisor start correlation.

use super::*;
use sha2::Digest;
use std::time::UNIX_EPOCH;

/// Resolves a pending start when the window receives its new supervisor snapshot.
pub fn session_started(
    app: &mut crate::app::App,
    session: dawsha_core::ids::SessionId,
    kind: crate::pane::Kind,
    folder: &str,
) {
    let now = Instant::now();
    app.remote_pending_starts
        .retain(|pending| pending.deadline > now);
    let Some(index) = app
        .remote_pending_starts
        .iter()
        .position(|pending| pending.kind == kind && pending.folder == folder)
    else {
        return;
    };
    if let Some(pending) = app.remote_pending_starts.get(index) {
        app.remote_managed_sessions.insert(session);
        let _ = pending
            .reply
            .send(Ok(RemoteReply::Json(json!({"id":session.to_string()}))));
    }
    app.remote_pending_starts.remove(index);
}

/// Expires start requests whose supervisor process did not produce a session snapshot in time.
pub fn expire_starts(app: &mut crate::app::App, now: Instant) {
    let mut pending = Vec::new();
    app.remote_pending_starts.retain(|start| {
        if start.deadline <= now {
            pending.push(start.reply.clone());
            false
        } else {
            true
        }
    });
    for reply in pending {
        let _ = reply.send(Err("The session did not start in time.".to_owned()));
    }
}

/// The phone's name for a saved project folder; it stays the same when the list is reordered.
pub fn project_id(folder: &str) -> String {
    let digest = sha2::Sha256::digest(folder.as_bytes());
    let hex = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("project-{hex}")
}

/// Resolves a phone project identifier only against folders already saved in Settings.
pub fn configured_folder(app: &crate::app::App, id: &str) -> Option<String> {
    remote_projects(app)
        .into_iter()
        .find(|folder| project_id(folder) == id)
}

pub(super) fn saved_session_exists(folder: &str, agent: &str, id: &str) -> bool {
    match agent {
        "claude" => dawsha_agents::scan::claude_projects_dir().is_some_and(|home| {
            dawsha_agents::scan::claude_sessions(&home, folder, crate::app::RESUME_LIMIT)
                .iter()
                .any(|session| session.id == id)
        }),
        "codex" => dawsha_agents::scan::codex_home().is_some_and(|home| {
            dawsha_agents::scan::codex_sessions(&home, folder, crate::app::RESUME_LIMIT)
                .iter()
                .any(|session| session.id == id)
        }),
        _ => false,
    }
}

/// The folders of the saved projects. A folder that was only opened once is not offered.
pub(super) fn remote_projects(app: &crate::app::App) -> Vec<String> {
    project_names(app)
        .into_iter()
        .map(|(folder, _)| folder.to_owned())
        .collect()
}

fn project_names(app: &crate::app::App) -> Vec<(&str, &str)> {
    let mut found: Vec<(&str, &str)> = Vec::new();
    for project in &app.settings.sidebar.projects {
        let folder = project.folder.as_str();
        let new = !found.iter().any(|(known, _)| *known == folder);
        if !folder.is_empty() && new && found.len() < MAX_REMOTE_PROJECTS {
            found.push((folder, project.name.as_str()));
        }
    }
    found
}

/// The project folders with their public ids and saved names.
pub(super) fn project_folders(app: &crate::app::App) -> Vec<(String, Value)> {
    project_names(app)
        .into_iter()
        .map(|(folder, name)| {
            let project =
                json!({"id":project_id(folder),"name":name,"defaultAgent":"claude","sessions":[]});
            (folder.to_owned(), project)
        })
        .collect()
}

/// Adds each project's newest saved sessions. Reads the disk, so never call it on the window thread.
pub(super) fn with_sessions(projects: Vec<(String, Value)>) -> Value {
    let claude = dawsha_agents::scan::claude_projects_dir();
    let codex = dawsha_agents::scan::codex_home();
    let limit = MAX_PROJECT_SESSIONS;
    let filled = projects.into_iter().map(|(folder, mut project)| {
        let mut sessions = Vec::new();
        if let Some(home) = &claude {
            sessions.extend(dawsha_agents::scan::claude_sessions(home, &folder, limit));
        }
        if let Some(home) = &codex {
            sessions.extend(dawsha_agents::scan::codex_sessions(home, &folder, limit));
        }
        sessions.sort_by_key(|session| std::cmp::Reverse(session.modified));
        sessions.truncate(limit);
        project["sessions"] = sessions
            .into_iter()
            .map(|session| {
                let modified = session
                    .modified
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis());
                let agent = match session.agent {
                    dawsha_agents::scan::Agent::Claude => "claude",
                    dawsha_agents::scan::Agent::Codex => "codex",
                    dawsha_agents::scan::Agent::Agy => "agy",
                };
                json!({"id":session.id,"title":session.title,"modifiedAt":modified,"agent":agent})
            })
            .collect();
        project
    });
    Value::Array(filled.collect())
}

/// How far the session's to-do list is, and whether its step is held because the session is not at work.
fn steps_json(app: &crate::app::App, pane: &crate::pane::Pane) -> Value {
    let session = pane.snapshot.session;
    let Some(progress) = app.todo_feed.get(&session) else {
        return Value::Null;
    };
    let held = crate::todo_truth::active(app.todo_plans.get(&session).map(Vec::as_slice));
    let state = Some(crate::app::sidebar::pane_state(pane));
    let paused = !crate::todo_truth::turns(state) && held > 0;
    json!({
        "done": progress.done,
        "total": progress.total,
        "paused": if paused { held } else { 0 }
    })
}

/// The public facts about one agent terminal.
pub(super) fn terminal_json(app: &crate::app::App, pane: &crate::pane::Pane) -> Value {
    let folder = pane.launch.as_ref().map(|launch| launch.cwd.as_str());
    let projects = remote_projects(app);
    let project = folder
        .filter(|folder| projects.iter().any(|known| known == folder))
        .map(project_id);
    json!({
        "id": pane.snapshot.session.to_string(),
        "title": pane.name,
        "agent": pane.kind.agent(),
        "cols": pane.snapshot.cols,
        "rows": pane.snapshot.rows,
        "projectId": project,
        "startedAt": pane.launch.as_ref().map(|launch| launch.started_at).unwrap_or(0),
        "remoteManaged": app.remote_managed_sessions.contains(&pane.snapshot.session),
        "steps": steps_json(app, pane)
    })
}

pub(super) fn active_sessions_json(app: &crate::app::App) -> Value {
    Value::Array(
        app.panes
            .iter()
            .filter(|pane| !pane.ended() && pane.kind.agent().is_some())
            .take(MAX_SNAPSHOT_SESSIONS)
            .map(|pane| terminal_json(app, pane))
            .collect(),
    )
}
