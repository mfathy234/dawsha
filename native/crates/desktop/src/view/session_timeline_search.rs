//! The results of searching every session, grouped by session.

use super::send;
use crate::app::session_timeline::{clock, TimelineMsg};
use crate::app::{App, Msg};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use dawsha_agents::scan::Agent;
use iced::widget::{column, row, Column, Space};
use iced::{Alignment, Element, Length};

fn agent_name(agent: Option<Agent>) -> &'static str {
    match agent {
        None => "Any agent",
        Some(Agent::Claude) => "Claude",
        Some(Agent::Codex) => "Codex",
        Some(Agent::Agy) => "Antigravity",
    }
}

fn filters<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.panel.timeline.everywhere;
    let popup = state.agent_menu.then(|| {
        let items = [
            None,
            Some(Agent::Claude),
            Some(Agent::Codex),
            Some(Agent::Agy),
        ]
        .into_iter()
        .map(|agent| {
            ui::menu_item(
                look,
                ui::Lead::None,
                agent_name(agent),
                None,
                agent == state.agent,
                Some(send(TimelineMsg::Agent(agent))),
            )
        })
        .collect();
        ui::menu(look, 180.0, items)
    });
    let agent = ui::hung_menu(
        ui::http_buttons::drop_button(
            look,
            None,
            agent_name(state.agent),
            Length::Shrink,
            send(TimelineMsg::AgentMenu(!state.agent_menu)),
        ),
        popup,
        send(TimelineMsg::AgentMenu(false)),
    );
    let only = state.this_project;
    let project = ui::btn(
        look,
        if only { Kind::Default } else { Kind::Ghost },
        "This project",
    )
    .size(Size::Sm)
    .on_press(send(TimelineMsg::ThisProject(!only)));
    row![agent, project]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .into()
}

pub(super) fn results<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.panel.timeline.everywhere;
    let query = app.panel.timeline.search.trim().to_owned();
    let found = state.report.as_ref();
    let words = if let Some(error) = &state.error {
        error.clone()
    } else if query.is_empty() {
        "Type to search the prompts, replies, files, commands and test results of every session."
            .to_owned()
    } else if state.searching {
        "Searching…".to_owned()
    } else {
        match found {
            Some(report) if report.groups.is_empty() => format!("No session has \"{query}\"."),
            Some(report) => {
                let count = report.groups.len();
                let plural = if count == 1 { "" } else { "s" };
                let more = if report.more {
                    " Showing the newest sessions with matches; narrow the search to see others."
                } else {
                    ""
                };
                format!("{count} session{plural} with matches.{more}")
            }
            None => String::new(),
        }
    };
    let ink = if state.error.is_some() {
        Ink::Danger
    } else {
        Ink::Text3
    };
    let mut list = column![
        filters(app, look),
        ui::tc(look, Role::Secondary, ink, words).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP3);
    for (index, group) in found.iter().flat_map(|r| r.groups.iter().enumerate()) {
        let project = dawsha_timeline::timeline::basename(&group.folder);
        let meta = format!(
            "{} · {} · {} match{}",
            agent_name(Some(group.agent)),
            ui::isolate(project),
            group.total,
            if group.total == 1 { "" } else { "es" }
        );
        let theme = *look;
        let title = column![
            row![
                ui::icon_ink(look, icons::CHEVRON_RIGHT, ui::tokens::ICON_SM, Ink::Text3),
                iced::widget::container(ui::fit_line(
                    look,
                    Role::Label,
                    Ink::Text,
                    ui::isolate(&group.title)
                ))
                .width(Length::Fill)
                .clip(true),
            ]
            .spacing(ui::tokens::SP1),
            ui::line(look, Role::Caption, Ink::Text3, meta),
        ]
        .spacing(2);
        let mut hits = Column::new().spacing(2).push(
            ui::press::press(title)
                .width(Length::Fill)
                .padding(ui::tokens::SP1)
                .on_press(send(TimelineMsg::OpenResult(index, None)))
                .style(move |_, status| ui::menu::item_style(&theme, false, status)),
        );
        for (at, hit) in group.hits.iter().enumerate() {
            let text: String = hit.snippet.iter().map(|part| part.text.as_str()).collect();
            let line = row![
                ui::line(look, Role::Caption, Ink::Text3, clock(hit.at)),
                ui::highlighted(look, Role::Secondary, Ink::Text2, &text, &query),
            ]
            .spacing(ui::tokens::SP2);
            hits = hits.push(
                ui::press::press(line)
                    .width(Length::Fill)
                    .padding(ui::tokens::SP1)
                    .on_press(send(TimelineMsg::OpenResult(index, Some(at))))
                    .style(move |_, status| ui::menu::item_style(&theme, false, status)),
            );
        }
        list = list.push(ui::card::seam(look)).push(hits);
    }
    list.push(Space::new()).into()
}
