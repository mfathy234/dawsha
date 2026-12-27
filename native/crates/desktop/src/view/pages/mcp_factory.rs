//! `dawsha-factory` on the MCP page: its tools, and the projects where the person turned it on.

use super::mcp::{switch_card, switches, tool_row};
use crate::app::session_tools::SessionToolMsg;
use crate::app::{App, Msg};
use crate::ui::{self, icons, Look};
use iced::Element;

/// Projects listed at most.
const PROJECTS_MAX: usize = 40;

/// What each tool does, in the order of `factory_mcp::TOOLS`.
const TOOLS: [&str; 5] = [
    "Read the inbox of its project",
    "Add something for you to look at",
    "List the runs of its project",
    "Read how a run stands",
    "Leave a goal for you to open. It starts nothing",
];

pub(super) fn card(app: &App, look: &Look) -> Element<'static, Msg> {
    let access = &app.settings.factory_tools;
    let tools = dawsha_cli::factory_mcp::TOOLS
        .iter()
        .zip(TOOLS)
        .enumerate()
        .map(|(tool, (id, about))| {
            let switch = ui::toggle(look, access.tool(tool), move |on| {
                Msg::SessionTools(SessionToolMsg::FactoryAccess(tool, on))
            });
            tool_row(look, id, about, switch)
        });
    let folders = app.settings.project_folders();
    let projects = folders.into_iter().take(PROJECTS_MAX).map(|folder| {
        let name = ui::fit_text(&crate::cli::project_name(app, &folder), 18);
        let on = access.is_on(&folder);
        let switch = ui::toggle(look, on, move |on| {
            Msg::SessionTools(SessionToolMsg::FactoryProject(folder.clone(), on))
        });
        project_row(look, name, switch)
    });
    let words = switches(
        look,
        "Inbox and runs",
        "dawsha-factory",
        "For your own sessions, in the projects you switch on. Agents never start a run or agree to a plan.",
        tools.chain(projects).collect(),
    );
    switch_card(look, icons::TOOL_AGENT, words)
}

fn project_row(look: &Look, name: String, switch: Element<'static, Msg>) -> Element<'static, Msg> {
    use crate::ui::{tokens::SP2, Ink, Role};
    iced::widget::row![
        ui::tc(look, Role::Body, Ink::Text, name).width(iced::Length::Fill),
        switch,
    ]
    .spacing(SP2)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}
