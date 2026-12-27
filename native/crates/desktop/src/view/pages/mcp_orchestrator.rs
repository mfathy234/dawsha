//! The card of `dawsha-orchestrator` on the MCP page: a switch for every tool, by who is given it.

use crate::app::orchestrator::OrchestratorMsg;
use crate::app::{App, Msg};
use crate::ui::tokens::{SP1, SP2, SP4};
use crate::ui::{self, icons, Ink, Look, Role};
use dawsha_cli::orchestrator_mcp::{PLANNER_TOOLS, WORKER_TOOLS};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Padding};

const ICON: f32 = 16.0;
const TOOL_NAME: f32 = 126.0;
/// The tools of the steps after a task's checks: each is used by the one kind of session it is for.
const AFTER: [&str; 3] = ["tried", "found", "weed"];

fn about(tool: &str) -> &'static str {
    match tool {
        "ask" => "Ask the Orchestrator before changing something shared",
        "report" => "Say that a step is done or stuck",
        "work_get" => "Read the plan and who does what",
        "rules_get" => "Read the project rules",
        "tried" => "Show a picture of the task tried in the app",
        "found" => "Report a problem found while trying to break the work",
        "weed" => "Hand in one small clean-up for you to keep or drop",
        "plan_set" => "Write the plan you agree to",
        "task_start" => "Start a task with an agent, in its own worktree",
        "task_accept" => "Accept work that passed its checks, or send it back",
        "rule_add" => "Save your answer as a project rule",
        "answer" => "Answer a worker's question, or leave it to you",
        _ => "",
    }
}

pub(super) fn card(app: &App, look: &Look) -> Element<'static, Msg> {
    let name = row![
        ui::tc(look, Role::CardTitle, Ink::Text, "Orchestrator"),
        ui::tc(look, Role::Mono, Ink::Text3, "dawsha-orchestrator"),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let words = column![
        name,
        ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            "Starts with the Orchestrator and stops with it.",
        ),
    ]
    .spacing(SP1)
    .width(Length::Fill);
    let own = PLANNER_TOOLS
        .iter()
        .filter(|tool| !WORKER_TOOLS.contains(tool));
    let every = WORKER_TOOLS.iter().filter(|tool| !AFTER.contains(tool));
    let words = group(app, look, words, "Every worker", every);
    let words = group(app, look, words, "After the checks", AFTER.iter());
    let words = group(app, look, words, "Only the Orchestrator", own);
    ui::flat_card(
        look,
        row![ui::icon_sized(icons::RELAY, ICON, look.p.text2), words].spacing(SP4),
    )
    .width(Length::Fill)
    .into()
}

fn group<'a>(
    app: &App,
    look: &Look,
    mut words: Column<'static, Msg>,
    title: &'static str,
    tools: impl Iterator<Item = &'a &'static str>,
) -> Column<'static, Msg> {
    words = words.push(
        container(ui::tc(look, Role::Secondary, Ink::Text3, title)).padding(Padding::ZERO.top(SP2)),
    );
    for &tool in tools {
        let switch = ui::toggle(look, app.settings.orchestrator.tool_on(tool), move |on| {
            Msg::Orchestrator(OrchestratorMsg::Tool(tool.to_owned(), on))
        });
        let entry = row![
            ui::tc(look, Role::Mono, Ink::Text, tool).width(Length::Fixed(TOOL_NAME)),
            ui::tc(look, Role::Body, Ink::Text2, about(tool)).width(Length::Fill),
            switch,
        ]
        .spacing(SP2)
        .align_y(Vertical::Center);
        words = words
            .push(container(ui::rule(look)).padding(Padding::ZERO.top(SP2)))
            .push(entry);
    }
    words
}
