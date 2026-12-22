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
use dawsha_recap::work_dashboard::{active_ms, WorkReport};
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
    if let Some(reports) = &app.home.reports {
        let now = crate::services::now_millis();
        let start = crate::home_day::day_start(now);
        let yesterday_end = reports[0].start.saturating_add(now.saturating_sub(start));
        let yesterday = period_total(&reports[0], reports[0].start, yesterday_end);
        body = body.push(ui::tc(
            &look,
            Role::Secondary,
            Ink::Text2,
            compare_text(
                "Against yesterday at this time",
                app.home.recap.as_ref().map_or(0, |recap| recap.total_ms),
                yesterday,
            ),
        ));
    }
    card("What I worked on", body, p)
}

/// The weekly work card: active time this week compared with last week at the same point.
pub(super) fn week_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = Look::new(p);
    let body = match &app.home.reports {
        Some(reports) => {
            let now = crate::services::now_millis();
            let elapsed = now.saturating_sub(reports[1].start);
            let current = period_total(&reports[1], reports[1].start, now);
            let previous = period_total(
                &reports[2],
                reports[2].start,
                reports[2].start.saturating_add(elapsed),
            );
            let mut days = Column::new().spacing(ui::tokens::SP2).push(ui::tc(
                &look,
                Role::SectionTitle,
                Ink::Text,
                format!("{} this week", crate::home::span_text(current)),
            ));
            days = days.push(ui::tc(
                &look,
                Role::Secondary,
                Ink::Text2,
                compare_text("Against last week at this point", current, previous),
            ));
            days
        }
        None => Column::new().push(ui::empty_line(&look, "Reading this week…")),
    };
    card("This week", body, p)
}

fn period_total(report: &WorkReport, start: i64, end: i64) -> i64 {
    report
        .items
        .iter()
        .map(|item| active_ms(item, start, end))
        .fold(0_i64, i64::saturating_add)
}

fn compare_text(label: &str, current: i64, previous: i64) -> String {
    let difference = current.saturating_sub(previous);
    let percent = if previous > 0 {
        difference.saturating_mul(100) / previous
    } else if current > 0 {
        100
    } else {
        0
    };
    format!(
        "{label}: {}{}%",
        if percent > 0 { "+" } else { "" },
        percent
    )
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
