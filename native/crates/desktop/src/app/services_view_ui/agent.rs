//! "Send to agent": the sessions on offer and the prompt made from the log lines.

use dawsha_services::agent_handoff::{debug_prompt, Target};
use iced::Task;

use super::{container_name, followed_port, project_list};
use crate::app::services_ui::notice;
use crate::app::{App, Layout, Msg, LAUNCHERS};

/// The panes an agent runs in: the shown project's own, or every live one when it has none.
pub fn agent_sessions(app: &App) -> Vec<usize> {
    let live = crate::app::db::ask_sessions(app);
    let folder = app.services.folder.as_deref().unwrap_or_default();
    let own: Vec<usize> = live
        .iter()
        .copied()
        .filter(|&at| {
            app.panes[at]
                .launch
                .as_ref()
                .is_some_and(|launch| crate::recent::same(&launch.cwd, folder))
        })
        .collect();
    if own.is_empty() {
        live
    } else {
        own
    }
}

fn prompt(app: &App) -> Option<String> {
    let line = app.services.view.agent_menu?;
    let rows = &app.services.view.rows;
    let row = line.and_then(|at| rows.get(at));
    if rows.is_empty() {
        return None;
    }
    let port = followed_port(app);
    let container = container_name(app);
    let name = container
        .or_else(|| port.map(|port| port.name.as_str()))
        .or_else(|| row.map(|row| row.name.as_str()))
        .unwrap_or("the selected run");
    let folder = app.services.folder.as_deref().unwrap_or_default();
    let project = project_list(app)
        .into_iter()
        .find(|(path, _)| crate::recent::same(path, folder))
        .map(|(_, name)| name);
    Some(crate::ask_mask::mask_logins(&debug_prompt(
        &Target {
            service: name,
            port: port.map(|port| port.port),
            container,
            project: project.as_deref(),
        },
        rows,
        row,
    )))
}

pub(super) fn into_session(app: &mut App, index: usize) -> Task<Msg> {
    let text = prompt(app);
    app.services.view.agent_menu = None;
    let Some(text) = text else {
        notice(app, "There are no log lines to send yet.", false);
        return Task::none();
    };
    match crate::app::pr_watch::insert_into_pane(app, index, &text) {
        Ok(name) => {
            notice(
                app,
                &format!("Added to {name}. Press Enter there to send it."),
                false,
            );
        }
        Err(refusal) => notice(app, &refusal, true),
    }
    Task::none()
}

pub(super) fn into_new(app: &mut App, index: usize) -> Task<Msg> {
    let text = prompt(app);
    app.services.view.agent_menu = None;
    let (Some(text), Some(folder), true) =
        (text, app.services.folder.clone(), index < LAUNCHERS.len())
    else {
        return Task::none();
    };
    crate::app::worktree_flow::start_unsent_in(app, index, text, folder);
    Task::done(Msg::SetLayout(Layout::Focus))
}
