//! What agent control reads from the panes: their state, names, projects and screens.

use super::App;
use crate::agent_control::agent_name;
use crate::agent_control::flows::ReadState;
use crate::agent_control::rules::{project_for_folder, Scope};
use crate::pane::{Pane, STATUS_TAIL_ROWS};
use dawsha_core::ids::SessionId;
use dawsha_status::prompt::parse_menu_prompt;
use dawsha_status::rules::{detect_permission_prompt, RuleState};
use serde_json::{json, Value};

pub(super) fn pane(app: &App, session: SessionId) -> Option<&Pane> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
}

/// The last rows of the screen, as the person reads them.
pub(super) fn screen_of(app: &App, session: SessionId, rows: usize) -> String {
    let Some(pane) = pane(app, session) else {
        return String::new();
    };
    let mut lines = pane.reading_lines();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    lines.split_off(lines.len().saturating_sub(rows)).join("\n")
}

/// One of working, needs, idle, exited, or gone when the pane is no longer open.
pub(super) fn read_state(app: &App, session: SessionId) -> ReadState {
    let Some(pane) = pane(app, session) else {
        return ReadState::Gone;
    };
    if pane.ended() {
        return ReadState::Exited;
    }
    let agent = pane.kind.agent().unwrap_or("shell");
    let tail = screen_of(app, session, STATUS_TAIL_ROWS);
    if detect_permission_prompt(&tail, agent) || parse_menu_prompt(&tail).is_some() {
        return ReadState::Needs;
    }
    match crate::pane::read_activity(pane, &app.agent_settings.rules) {
        Some(RuleState::Blocked) => ReadState::Needs,
        Some(RuleState::Working) => ReadState::Working,
        _ => ReadState::Idle,
    }
}

/// The project folder that holds the pane's own folder.
pub(super) fn project_of(app: &App, session: SessionId) -> Option<String> {
    let cwd = &pane(app, session)?.launch.as_ref()?.cwd;
    project_for_folder(&app.settings.recent_folders, cwd).map(str::to_string)
}

/// "Claude Code (Platforms)": which agent, in which project.
pub(super) fn label_of(app: &App, session: SessionId) -> String {
    let Some(pane) = pane(app, session) else {
        return "A closed pane".into();
    };
    let project = project_of(app, session)
        .map(|folder| crate::cli::project_name(app, &folder))
        .unwrap_or_else(|| pane.name.clone());
    format!(
        "{} ({project})",
        agent_name(pane.kind.agent().unwrap_or("shell"))
    )
}

/// The pane that opened this one, if an agent did.
pub(super) fn opener(app: &App, session: SessionId) -> Option<(String, String, String)> {
    let started = pane(app, session)?.launch.as_ref()?.started_at;
    let saved = app
        .settings
        .agent_opened
        .get(&super::files::scm::baseline_key(session, started))?;
    Some((saved.by.clone(), saved.agent.clone(), saved.name.clone()))
}

pub(super) fn scope_of(app: &App, session: SessionId) -> Option<Scope> {
    pane(app, session)?;
    Some(Scope {
        id: session.0.to_string(),
        project: project_of(app, session),
        opened_by: opener(app, session).map(|(by, ..)| by),
    })
}

/// Every agent session, for `dawsha agent list`.
pub(super) fn session_entries(app: &App, caller: SessionId) -> Value {
    let entries = app.panes.iter().filter_map(|pane| {
        let agent = pane.kind.agent()?;
        let session = pane.snapshot.session;
        let cwd = pane
            .launch
            .as_ref()
            .map_or("", |launch| launch.cwd.as_str());
        let by = opener(app, session)
            .map(|(id, agent, name)| json!({ "id": id, "name": name, "agent": agent }));
        let mut entry = json!({
            "id": session.0.to_string(),
            "name": pane.name,
            "agent": agent,
            "state": read_state(app, session).word(),
            "cwd": cwd,
            "openedBy": by,
        });
        if session == caller {
            entry["self"] = Value::Bool(true);
        }
        Some(entry)
    });
    Value::Array(entries.collect())
}
