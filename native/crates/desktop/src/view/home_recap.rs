//! Work recap and usage cards shown on the Home board.

const BAR_PX: f32 = 96.0;
const BAR_WIDTH: f32 = 6.0;
const TILE_COUNT: usize = 3;

use crate::app::{App, Msg};
use crate::home::{bar_heights, changes_text, span_text};
use crate::home_data::HomeUsage;
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role, Tile};
use crate::view::home::card;
use chrono::{Local, Timelike};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_recap::{RecapRow, TodayRecap};
use iced::widget::{column, Column, Container, Row, Space};
use iced::{Element, Length};

pub(super) fn recap_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &app.home.recap_error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    match &app.home.recap {
        None if app.home.recap_error.is_none() => {
            body = body.push(ui::empty_line(&look, "Reading today’s sessions…"))
        }
        None => {}
        Some(recap) => body = body.push(recap_rows(recap, p)),
    }
    card("What I worked on", body, p)
}

fn recap_rows(recap: &TodayRecap, p: Palette) -> Column<'static, Msg> {
    let look = Look::new(p);
    if recap.rows.is_empty() {
        return Column::new().push(ui::empty_line(&look, "No sessions yet today."));
    }
    let mut list = Column::new().spacing(ui::tokens::SP2).push(ui::tc(
        &look,
        Role::Secondary,
        Ink::Text2,
        format!(
            "You worked {} over {} session{}.",
            span_text(recap.total_ms),
            recap.rows.len(),
            if recap.rows.len() == 1 { "" } else { "s" }
        ),
    ));
    for item in &recap.rows {
        list = list.push(recap_row(item, p));
    }
    list
}

fn recap_row(item: &RecapRow, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    ui::list_row(&look, item.title.clone())
        .secondary(format!(
            "{} · {} · {}",
            item.project,
            agent_name(item.agent),
            span_text(item.active_ms)
        ))
        .meta(changes_text(item.files, item.added, item.removed))
        .into()
}

fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}

pub(super) fn usage_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &app.home.usage_error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    match &app.home.usage {
        None if app.home.usage_error.is_none() => {
            body = body.push(ui::empty_line(&look, "Reading usage…"))
        }
        None => {}
        Some(usage) => body = usage_body(body, usage, p),
    }
    card("Usage", body, p)
}

fn usage_body(body: Column<'static, Msg>, usage: &HomeUsage, p: Palette) -> Column<'static, Msg> {
    let look = Look::new(p);
    let mut tiles = Row::new().spacing(ui::tokens::SP2);
    for tile in usage.view.today.tiles.iter().take(TILE_COUNT) {
        tiles = tiles.push(
            ui::tile(
                &look,
                Tile::Raised,
                column![
                    ui::tc(&look, Role::Caption, Ink::Text3, tile.label.clone()),
                    ui::t(&look, Role::PageTitle, tile.value.clone()),
                ]
                .spacing(2),
            )
            .width(Length::Fill),
        );
    }
    let hour = Local::now().hour() as usize;
    let chart = if usage.hourly.iter().any(|value| *value > 0.0) {
        hourly_chart(&usage.hourly, hour, p)
    } else {
        ui::empty_line(&look, "No usage yet today.")
    };
    body.push(tiles).push(chart).push(week_line(usage, p))
}

fn week_line(usage: &HomeUsage, p: Palette) -> Element<'static, Msg> {
    let value = usage
        .view
        .week
        .tiles
        .first()
        .map(|tile| format!("Last 7 days: {}", tile.value))
        .unwrap_or_default();
    ui::tc(&Look::new(p), Role::Secondary, Ink::Text2, value).into()
}

/// One bar per hour of today, drawn from the bottom; the current hour is in the accent color.
fn hourly_chart(values: &[f64], current: usize, p: Palette) -> Element<'static, Msg> {
    let heights = bar_heights(values, BAR_PX);
    let bars = heights
        .iter()
        .enumerate()
        .map(|(hour, height)| -> Element<'static, Msg> {
            let tone = if hour == current { p.accent } else { p.working };
            column![
                Space::new().height(Length::Fixed(BAR_PX - height)),
                ui::swatch(tone, BAR_WIDTH, *height, 2.0),
            ]
            .into()
        });
    Row::with_children(bars)
        .spacing(2)
        .align_y(iced::Alignment::End)
        .into()
}
