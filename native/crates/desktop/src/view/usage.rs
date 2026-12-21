//! The Usage tab: today's and weekly totals, agent and project breakdowns, and notes.

use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Look, Role, Tile};
use crate::usage_view::{AgentLine, ProjectLine, Summary, Tile as UsageTile, UsageView};
use iced::alignment::Alignment;
use iced::widget::{column, row, Column};
use iced::{Element, Length};

/// Width of a project's share bar.
const SHARE_WIDTH: f32 = 90.0;

pub(super) fn usage_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let usage = &app.panel.usage;
    let mut body = Column::new().spacing(ui::tokens::SP6);
    if let Some(error) = &usage.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    match &usage.view {
        None if usage.loading => {
            body = body.push(ui::loading(&look, "Reading your agents' history…"))
        }
        None => {}
        Some(view) => body = body.push(sections(view, &look)),
    }
    body.into()
}

fn sections<'a>(view: &'a UsageView, look: &Look) -> Column<'a, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP6);
    body = body.push(today(&view.today, look));
    body = body.push(week(&view.week, look));
    for line in &view.notes {
        body = body.push(ui::t(look, Role::Caption, line.clone()));
    }
    body
}

fn today(summary: &Summary, look: &Look) -> Element<'static, Msg> {
    let mut content = column![tiles(&summary.tiles, look)].spacing(ui::tokens::SP3);
    if let Some(empty) = &summary.empty {
        content = content.push(ui::empty_line(look, empty.clone()));
    }
    ui::section(look, "Today", None, content)
}

fn week(summary: &Summary, look: &Look) -> Element<'static, Msg> {
    let mut content = column![tiles(&summary.tiles, look)].spacing(ui::tokens::SP3);
    if let Some(empty) = &summary.empty {
        content = content.push(ui::empty_line(look, empty.clone()));
        return ui::section(look, "This week", None, content);
    }
    content = content.push(by_agent(&summary.agents, look));
    content = content.push(by_project(summary, look));
    ui::section(look, "This week", None, content)
}

fn tiles(tiles: &[UsageTile], look: &Look) -> Element<'static, Msg> {
    let mut grid = row![].spacing(ui::tokens::SP2);
    for tile in tiles {
        grid = grid.push(tile_view(tile, look));
    }
    grid.wrap().into()
}

fn tile_view(tile: &UsageTile, look: &Look) -> Element<'static, Msg> {
    let mut content = column![
        ui::t(look, Role::Caption, tile.label.clone()),
        ui::t(look, Role::Display, tile.value.clone()),
    ]
    .spacing(ui::tokens::SP1);
    if let Some(note) = &tile.note {
        content = content.push(ui::t(look, Role::Secondary, note.clone()));
    }
    ui::tile(look, Tile::Raised, content)
        .width(Length::FillPortion(1))
        .into()
}

fn by_agent(agents: &[AgentLine], look: &Look) -> Element<'static, Msg> {
    if agents.is_empty() {
        return ui::section(
            look,
            "By agent",
            None,
            ui::empty_line(look, "No agents used in this range."),
        );
    }
    let mut rows = Column::new().spacing(ui::tokens::SP1);
    for agent in agents {
        rows = rows.push(
            ui::list_row(look, agent.name.clone())
                .secondary(format!("{} tokens · {} cost", agent.tokens, agent.cost))
                .meta(format!("{} sessions", agent.sessions)),
        );
    }
    ui::section(look, "By agent", None, rows)
}

fn by_project(summary: &Summary, look: &Look) -> Element<'static, Msg> {
    if let Some(none) = &summary.no_projects {
        return ui::section(look, "By project", None, ui::empty_line(look, none.clone()));
    }
    let mut rows = Column::new().spacing(ui::tokens::SP1);
    for project in &summary.projects {
        rows = rows.push(project_row(project, look));
    }
    ui::section(look, "By project", None, rows)
}

fn project_row(project: &ProjectLine, look: &Look) -> Element<'static, Msg> {
    let share = (SHARE_WIDTH * project.share.clamp(0.0, 1.0) as f32).max(2.0);
    let bar = ui::swatch::<Msg>(look.p.accent, share, 6.0, 3.0);
    let detail = row![bar, ui::t(look, Role::Caption, project_meta(project))]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    ui::list_row(look, project.name.clone())
        .secondary(format!("{} tokens · {} cost", project.tokens, project.cost))
        .trailing(detail)
        .into()
}

fn project_meta(project: &ProjectLine) -> String {
    let sessions = format!("{} sessions", project.sessions);
    match project.top_agent {
        Some(agent) => format!("{agent} · {sessions}"),
        None => sessions,
    }
}
