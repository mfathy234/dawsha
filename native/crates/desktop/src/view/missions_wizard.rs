//! The New mission form: the goal, the repository from the recent folders, the agent and how many workers run at once. Saving
//! makes a draft; nothing starts.

use super::widgets::{bold, control, primary, segment};
use crate::app::Msg;
use crate::missions_ui::WizardState;
use crate::recent;
use crate::theme::Palette;
use dawsha_missions::AGENTS;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Column, Space};
use iced::{Element, Length, Padding};

/// The most workers an agent brings to a mission: its implementer and its reviewer.
const MOST_WORKERS: i64 = 2;

/// The New mission form in place of the board.
pub(super) fn wizard_form(
    wizard: &WizardState,
    recent: &[String],
    p: Palette,
) -> Element<'static, Msg> {
    let draft = &wizard.draft;
    let mut body = Column::new()
        .spacing(14)
        .push(text("What should this mission deliver?").size(16).font(bold()).color(p.text))
        .push(hint("Describe the goal. Headings become milestones, list items become tasks, and acceptance criteria and scope sections are read with them.", p))
        .push(field_label("Goal", p))
        .push(
            text_input("Describe the goal", &draft.goal)
                .on_input(Msg::MissionGoal)
                .padding(Padding::from([6.0, 8.0])),
        )
        .push(field_label("Repository", p))
        .push(folder_list(recent, draft.folder.as_deref(), p))
        .push(field_label("Agent", p))
        .push(agent_choices(&draft.agent, p))
        .push(field_label("Concurrent jobs", p))
        .push(cap_choices(draft.cap, p))
        .push(hint("Saving a draft starts no workers. Approve separately after reviewing the plan.", p));
    if recent.is_empty() {
        body = body.push(hint("Add a Git repository to Dawsha first.", p));
    }
    if let Some(error) = &wizard.error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    let save = button(text("Save draft").size(13).font(bold()))
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| primary(p, status))
        .on_press_maybe((!wizard.saving).then_some(Msg::SaveNewMission));
    let actions = row![
        Space::new().width(Length::Fill),
        button(text("Cancel").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::CancelNewMission),
        save,
    ]
    .spacing(8);
    let page = column![scrollable(body).height(Length::Fill), actions].spacing(12);
    container(page)
        .padding(Padding::from([12.0, 16.0]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn hint(line: &str, p: Palette) -> Element<'static, Msg> {
    text(line.to_string()).size(12).color(p.text2).into()
}

fn field_label(name: &str, p: Palette) -> Element<'static, Msg> {
    text(name.to_string()).size(12).color(p.text3).into()
}

fn folder_list(recent: &[String], chosen: Option<&str>, p: Palette) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(6);
    for folder in recent {
        let selected = chosen == Some(folder.as_str());
        list = list.push(
            button(text(recent::label(folder)).size(13))
                .width(Length::Fill)
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, selected))
                .on_press(Msg::MissionFolder(folder.clone())),
        );
    }
    list.into()
}

fn agent_label(agent: &str) -> &'static str {
    match agent {
        "claude" => "Claude",
        "codex" => "Codex",
        _ => "Antigravity",
    }
}

fn agent_choices(chosen: &str, p: Palette) -> Element<'static, Msg> {
    let mut bar = row![].spacing(6);
    for agent in AGENTS {
        bar = bar.push(segment(
            agent_label(agent),
            chosen == agent,
            Msg::MissionAgent(agent.to_string()),
            p,
        ));
    }
    bar.into()
}

fn cap_choices(chosen: i64, p: Palette) -> Element<'static, Msg> {
    let mut bar = row![].spacing(6);
    for (n, label) in [(1, "1"), (MOST_WORKERS, "2")] {
        bar = bar.push(segment(label, chosen == n, Msg::MissionCap(n), p));
    }
    bar.into()
}
