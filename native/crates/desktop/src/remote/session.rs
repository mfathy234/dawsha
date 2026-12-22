//! Session listing, resume verification and supervisor start correlation.

use super::*;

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

pub(super) fn project_id(app: &crate::app::App, folder: &str) -> Option<String> {
    remote_projects(app)
        .iter()
        .position(|candidate| candidate == folder)
        .map(|index| format!("project-{index}"))
}

/// Maps the native Antigravity launcher to the remote browser's Gemini label.
pub(super) fn remote_agent(agent: Option<&str>) -> Option<&str> {
    agent.map(|name| if name == "agy" { "gemini" } else { name })
}

/// Resolves a phone project identifier only against folders already saved in Settings.
pub fn configured_folder(app: &crate::app::App, id: &str) -> Option<String> {
    let index = id.strip_prefix("project-")?.parse::<usize>().ok()?;
    remote_projects(app).get(index).cloned()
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

pub(super) fn remote_projects(app: &crate::app::App) -> Vec<String> {
    let mut folders = Vec::new();
    for folder in app
        .settings
        .folder
        .iter()
        .chain(app.settings.recent_folders.iter())
    {
        if !folder.is_empty() && !folders.contains(folder) && folders.len() < MAX_REMOTE_PROJECTS {
            folders.push(folder.clone());
        }
    }
    folders
}

pub(super) fn projects_json(app: &crate::app::App) -> Value {
    Value::Array(
        remote_projects(app)
            .iter()
            .enumerate()
            .map(|(index, folder)| {
                let name = std::path::Path::new(folder)
                    .file_name()
                    .and_then(|part| part.to_str())
                    .unwrap_or(folder);
                let sessions = app
                    .resumable
                    .as_deref()
                    .filter(|_| app.resumable_folder.as_deref() == Some(folder.as_str()))
                    .map_or_else(Vec::new, |sessions| {
                        sessions
                            .iter()
                            .map(|session| {
                                json!({
                                    "id": session.id,
                                    "title": session.title,
                                    "agent": match session.agent {
                                        dawsha_agents::scan::Agent::Claude => "claude",
                                        dawsha_agents::scan::Agent::Codex => "codex",
                                        dawsha_agents::scan::Agent::Agy => "gemini",
                                    }
                                })
                            })
                            .collect::<Vec<_>>()
                    });
                json!({
                    "id": format!("project-{index}"),
                    "name": name,
                    "defaultAgent": "codex",
                    "sessions": sessions
                })
            })
            .collect(),
    )
}

pub(super) fn scanned_projects_json(folders: &[String]) -> Value {
    Value::Array(
        folders
            .iter()
            .enumerate()
            .map(|(index, folder)| {
                let name = std::path::Path::new(folder)
                    .file_name()
                    .and_then(|part| part.to_str())
                    .unwrap_or(folder);
                let mut sessions = Vec::new();
                if let Some(home) = dawsha_agents::scan::claude_projects_dir() {
                    sessions.extend(
                        dawsha_agents::scan::claude_sessions(
                            &home,
                            folder,
                            crate::app::RESUME_LIMIT,
                        )
                        .into_iter()
                        .map(|session| {
                            json!({"id":session.id,"title":session.title,"agent":"claude"})
                        }),
                    );
                }
                if let Some(home) = dawsha_agents::scan::codex_home() {
                    sessions.extend(
                        dawsha_agents::scan::codex_sessions(
                            &home,
                            folder,
                            crate::app::RESUME_LIMIT,
                        )
                        .into_iter()
                        .map(|session| {
                            json!({"id":session.id,"title":session.title,"agent":"codex"})
                        }),
                    );
                }
                json!({
                    "id": format!("project-{index}"),
                    "name": name,
                    "defaultAgent": "codex",
                    "sessions": sessions
                })
            })
            .collect(),
    )
}

pub(super) fn active_sessions_json(app: &crate::app::App) -> Value {
    Value::Array(
        app.panes
            .iter()
            .filter(|pane| !pane.ended() && pane.kind.agent().is_some())
            .take(MAX_SNAPSHOT_SESSIONS)
            .map(|pane| {
                let folder = pane.launch.as_ref().map(|launch| launch.cwd.as_str());
                json!({
                    "id": pane.snapshot.session.to_string(),
                    "title": pane.name,
                    "agent": remote_agent(pane.kind.agent()),
                    "cols": pane.snapshot.cols,
                    "rows": pane.snapshot.rows,
                    "projectId": folder.and_then(|folder| project_id(app, folder)),
                    "startedAt": pane.launch.as_ref().map(|launch| launch.started_at).unwrap_or(0)
                })
            })
            .collect(),
    )
}
