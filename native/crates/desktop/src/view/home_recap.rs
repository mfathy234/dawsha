//! Work recap and usage cards shown on the Home board.

const BAR_PX: f32 = 96.0;
const BAR_WIDTH: f32 = 6.0;
const TILE_COUNT: usize = 3;

use crate::app::{App, Msg};
use crate::home::{bar_heights, changes_text, span_text};
use crate::home_data::HomeUsage;
use crate::theme::Palette;
use crate::view::home::{card, rounded};
use crate::view::panel::note;
use crate::view::widgets::{bold, surface};
use chrono::{Local, Timelike};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_recap::{RecapRow, TodayRecap};
use iced::widget::{column, container, text, Column, Container, Row, Space};
use iced::Padding;
use iced::{Element, Length};

pub(super) fn recap_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let mut body = Column::new().spacing(10);
    if let Some(error) = &app.home.recap_error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    match &app.home.recap {
        None if app.home.recap_error.is_none() => {
            body = body.push(note("Reading today’s sessions…", p))
        }
        None => {}
        Some(recap) => body = body.push(recap_rows(recap, p)),
    }
    card("What I worked on", body, p)
}

fn recap_rows(recap: &TodayRecap, p: Palette) -> Column<'static, Msg> {
    if recap.rows.is_empty() {
        return Column::new().push(note("No sessions yet today.", p));
    }
    let mut list = Column::new().spacing(8).push(
        text(format!(
            "You worked {} over {} session{}.",
            span_text(recap.total_ms),
            recap.rows.len(),
            if recap.rows.len() == 1 { "" } else { "s" }
        ))
        .size(12)
        .color(p.text2),
    );
    for item in &recap.rows {
        list = list.push(recap_row(item, p));
    }
    list
}

fn recap_row(item: &RecapRow, p: Palette) -> Element<'static, Msg> {
    container(
        column![
            text(item.title.clone()).size(13).color(p.text),
            text(format!(
                "{} · {} · {}",
                item.project,
                agent_name(item.agent),
                span_text(item.active_ms)
            ))
            .size(11)
            .color(p.text3),
            text(changes_text(item.files, item.added, item.removed))
                .size(11)
                .color(p.text2),
        ]
        .spacing(2),
    )
    .padding(Padding::from([6.0, 8.0]))
    .width(Length::Fill)
    .style(move |_| surface(p.raised, Some(rounded(p.line))))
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
    let mut body = Column::new().spacing(12);
    if let Some(error) = &app.home.usage_error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    match &app.home.usage {
        None if app.home.usage_error.is_none() => body = body.push(note("Reading usage…", p)),
        None => {}
        Some(usage) => body = usage_body(body, usage, p),
    }
    card("Usage", body, p)
}

fn usage_body(body: Column<'static, Msg>, usage: &HomeUsage, p: Palette) -> Column<'static, Msg> {
    let mut tiles = Row::new().spacing(14);
    for tile in usage.view.today.tiles.iter().take(TILE_COUNT) {
        tiles = tiles.push(
            column![
                text(tile.label.clone()).size(11).color(p.text3),
                text(tile.value.clone()).size(16).font(bold()).color(p.text),
            ]
            .spacing(2),
        );
    }
    let hour = Local::now().hour() as usize;
    body.push(tiles)
        .push(hourly_chart(&usage.hourly, hour, p))
        .push(week_line(usage, p))
}

fn week_line(usage: &HomeUsage, p: Palette) -> Element<'static, Msg> {
    let value = usage
        .view
        .week
        .tiles
        .first()
        .map(|tile| format!("Last 7 days: {}", tile.value))
        .unwrap_or_default();
    text(value).size(12).color(p.text2).into()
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
                container(Space::new())
                    .width(Length::Fixed(BAR_WIDTH))
                    .height(Length::Fixed(*height))
                    .style(move |_| surface(tone, None)),
            ]
            .into()
        });
    Row::with_children(bars)
        .spacing(2)
        .align_y(iced::Alignment::End)
        .into()
}
