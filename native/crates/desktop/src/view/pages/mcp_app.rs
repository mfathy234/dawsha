//! `dawsha-app` on the MCP page: its tools, each with its switch.

use super::mcp::{switch_card, switches, tool_row};
use crate::app::session_tools::SessionToolMsg;
use crate::app::{App, Msg};
use crate::ui::{self, icons, Look};
use iced::Element;

/// What each tool does, in the order of `app_mcp::TOOLS`.
const TOOLS: [&str; 10] = [
    "Read what its project used, at API prices",
    "Read where the next release stands",
    "Suggest a version and notes. It cannot release",
    "Read who takes over at a limit",
    "Suggest another order for you to accept",
    "List leftovers of its project",
    "Suggest what to delete. It deletes nothing",
    "Suggest a mockup for a check",
    "Read where a screen differs from its mockup",
    "Read what happened while you were away",
];

pub(super) fn card(app: &App, look: &Look) -> Element<'static, Msg> {
    let access = app.settings.app_tools;
    let tools = dawsha_cli::app_mcp::TOOLS
        .iter()
        .zip(TOOLS)
        .enumerate()
        .map(|(tool, (id, about))| {
            let switch = ui::toggle(look, access.tool(tool), move |on| {
                Msg::SessionTools(SessionToolMsg::AppAccess(tool, on))
            });
            tool_row(look, id, about, switch)
        });
    let words = switches(
        look,
        "Costs, releases and clean-up",
        "dawsha-app",
        "Agents read and suggest for their own project. Releasing, deleting, switching and approving stay with you.",
        tools.collect(),
    );
    switch_card(look, icons::TOOL_AGENT, words)
}
