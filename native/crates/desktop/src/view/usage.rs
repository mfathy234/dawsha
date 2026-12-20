//! The Usage tab: today's and this week's totals as tiles, the By agent table, the By project list and the notes.

use super::panel::note;
use crate::app::{App, Msg};
use crate::theme::{Palette, RADIUS_CONTROL};
use crate::usage_view::{AgentLine, ProjectLine, Summary, Tile, UsageView};
use iced::widget::{column, container, row, text, Column, Space};
use iced::{Background, Border, Element, Length, Padding};

/// Height of a project's share bar.
const SHARE_HEIGHT: f32 = 4.0;
/// Width of a project's share bar.
const SHARE_WIDTH: f32 = 90.0;

pub(super) fn usage_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let usage = &app.panel.usage;
    let mut body = Column::new().spacing(16);
    if let Some(error) = &usage.error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    match &usage.view {
        None if usage.loading => body = body.push(note("Reading your agents' history…", p)),
        None => {}
        Some(view) => body = body.push(sections(view, p)),
    }
    body.into()
}

fn sections(view: &UsageView, p: Palette) -> Column<'_, Msg> {
    let mut body = Column::new().spacing(16);
    body = body.push(today(&view.today, p));
    body = body.push(week(&view.week, p));
    let mut notes = Column::new().spacing(4);
    for line in &view.notes {
        notes = notes.push(text(line.clone()).size(11).color(p.text3));
    }
    body.push(notes)
}

fn today(summary: &Summary, p: Palette) -> Column<'_, Msg> {
    let mut section = column![heading("Today", p)].spacing(8);
    section = section.push(tiles(&summary.tiles, p));
    if let Some(empty) = &summary.empty {
        section = section.push(note(empty.clone(), p));
    }
    section
}

fn week(summary: &Summary, p: Palette) -> Column<'_, Msg> {
    let mut section = column![heading("This week", p)].spacing(8);
    section = section.push(tiles(&summary.tiles, p));
    if let Some(empty) = &summary.empty {
        return section.push(note(empty.clone(), p));
    }
    section = section.push(by_agent(&summary.agents, p));
    section.push(by_project(summary, p))
}

fn heading(title: &str, p: Palette) -> Element<'_, Msg> {
    text(title.to_string())
        .size(13)
        .color(p.text)
        .font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..iced::Font::DEFAULT
        })
        .into()
}

fn tiles(tiles: &[Tile], p: Palette) -> Column<'_, Msg> {
    let mut grid = Column::new().spacing(8);
    for pair in tiles.chunks(2) {
        let mut line = row![].spacing(8);
        for tile in pair {
            line = line.push(tile_view(tile, p));
        }
        grid = grid.push(line);
    }
    grid
}

fn tile_view(tile: &Tile, p: Palette) -> Element<'_, Msg> {
    let mut body = column![
        text(tile.label.clone()).size(11).color(p.text3),
        text(tile.value.clone()).size(18).color(p.text),
    ]
    .spacing(2);
    if let Some(note) = &tile.note {
        body = body.push(text(note.clone()).size(11).color(p.text3));
    }
    container(body)
        .width(Length::Fill)
        .padding(Padding::from([8.0, 10.0]))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.surface)),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_CONTROL.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn by_agent(agents: &[AgentLine], p: Palette) -> Column<'_, Msg> {
    let mut table = column![heading("By agent", p)].spacing(6);
    if agents.is_empty() {
        return table.push(note("No agents used in this range.", p));
    }
    table = table.push(
        row![
            text("Agent").size(11).color(p.text3).width(Length::Fill),
            text("Sessions").size(11).color(p.text3),
            text("Tokens")
                .size(11)
                .color(p.text3)
                .width(Length::Fixed(60.0)),
            text("Cost")
                .size(11)
                .color(p.text3)
                .width(Length::Fixed(60.0)),
        ]
        .spacing(6),
    );
    for agent in agents {
        table = table.push(
            row![
                text(agent.name.clone())
                    .size(12)
                    .color(p.text)
                    .width(Length::Fill),
                text(agent.sessions.to_string()).size(12).color(p.text2),
                text(agent.tokens.clone())
                    .size(12)
                    .color(p.text2)
                    .width(Length::Fixed(60.0)),
                text(agent.cost.clone())
                    .size(12)
                    .color(p.text2)
                    .width(Length::Fixed(60.0)),
            ]
            .spacing(6),
        );
    }
    table
}

fn by_project(summary: &Summary, p: Palette) -> Column<'_, Msg> {
    let mut list = column![heading("By project", p)].spacing(6);
    if let Some(none) = &summary.no_projects {
        return list.push(note(none.clone(), p));
    }
    for project in &summary.projects {
        list = list.push(project_row(project, p));
    }
    list
}

fn project_row(project: &ProjectLine, p: Palette) -> Element<'_, Msg> {
    let share = (SHARE_WIDTH * project.share.clamp(0.0, 1.0) as f32).max(2.0);
    let bar = container(Space::new())
        .width(Length::Fixed(share))
        .height(Length::Fixed(SHARE_HEIGHT))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.accent)),
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    column![
        row![
            text(project.name.clone())
                .size(12)
                .color(p.text)
                .width(Length::Fill),
            text(project.tokens.clone()).size(12).color(p.text2),
            text(project.cost.clone()).size(12).color(p.text2),
        ]
        .spacing(6),
        row![bar, text(project_meta(project)).size(11).color(p.text3),]
            .spacing(8)
            .align_y(iced::Alignment::Center),
    ]
    .spacing(4)
    .into()
}

/// "Codex · 4 sessions", or "4 sessions" when no agent is known.
fn project_meta(project: &ProjectLine) -> String {
    let sessions = format!("{} sessions", project.sessions);
    match project.top_agent {
        Some(agent) => format!("{agent} · {sessions}"),
        None => sessions,
    }
}
