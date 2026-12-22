//! Settings > Agents: the installed agent tools and their versions.

use super::{action, line, Block, Keys};
use crate::app::{App, Msg};
use crate::ui::{self, Look, Role};

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let state = &app.agent_versions;
    let mut items = Vec::new();
    for tool in &state.rows {
        let installed = tool.installed.as_deref().unwrap_or("Not installed");
        let latest = if tool.name == "Antigravity CLI" {
            "Not checked for this agent"
        } else {
            tool.latest.as_deref().unwrap_or("Could not check")
        };
        let status = if tool.update_available {
            "Update available"
        } else if tool.installed.is_none() {
            "Not installed"
        } else if tool.name == "Antigravity CLI" {
            "Version checked"
        } else if tool.latest.is_some() {
            "Up to date"
        } else {
            "Could not check latest version"
        };
        items.push(line(
            look,
            tool.name,
            Some(format!("Installed: {installed} · Latest: {latest}")),
            ui::t(look, Role::Secondary, status),
            Keys::default(),
        ));
    }
    let hint = if state.rows.is_empty() && state.checking {
        "Checking installed agent versions…"
    } else if state.rows.is_empty() {
        "No version check has completed yet."
    } else {
        "Installed and latest versions of the command-line agents."
    };
    items.push(action(
        look,
        "Installs",
        Some(hint.into()),
        if state.checking {
            "Checking…"
        } else {
            "Check again"
        },
        (!state.checking).then_some(Msg::CheckAgentVersionsAgain),
    ));
    vec![Block::Panel(items)]
}
