//! Work recap and usage cards shown on the Home board.

const BAR_PX: f32 = 96.0;
const TILE_COUNT: usize = 3;
const WEEK_PX: f32 = 110.0;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

use crate::app::{App, HomeCardMsg, Msg};
use crate::home::{bar_heights, changes_text, span_text};
use crate::home_data::HomeUsage;
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role, Tile};
use chrono::{Local, Timelike};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{active_ms, WorkReport};
use dawsha_recap::work_recap::{RecapRow, TodayRecap};
use iced::widget::{column, row, Column, Row};
use iced::{Element, Length};

pub(super) fn recap_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &app.home.recap_error {
        body = body.push(ui::card_failed(
            &look,
            error.clone(),
            Msg::HomeCard(HomeCardMsg::Reload),
        ));
    }
    match &app.home.recap {
        None if app.home.recap_error.is_none() => {
            body = body.push(ui::card_loading(&look, ui::Shape::Lines))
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
    body.into()
}

/// The weekly work card: active time this week, the streak and the hours of each day.
pub(super) fn week_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if app.home.reports_error.is_some() {
        body = body.push(ui::card_failed(
            &look,
            "Could not read this week.",
            Msg::HomeCard(HomeCardMsg::Reload),
        ));
    }
    let Some(reports) = &app.home.reports else {
        if app.home.reports_error.is_none() {
            body = body.push(ui::card_loading(&look, ui::Shape::Chart(WEEK_PX)));
        }
        return body.into();
    };
    let now = crate::services::now_millis();
    let start = reports[1].start;
    let current = period_total(&reports[1], start, now);
    let previous = period_total(
        &reports[2],
        reports[2].start,
        reports[2].start.saturating_add(now.saturating_sub(start)),
    );
    let (daily, today) = daily_totals(&reports[1], now);
    let worked = daily.iter().filter(|ms| **ms > 0).count() as i64;
    let mut figure = row![
        ui::t(&look, Role::PageTitle, span_text(current)),
        ui::tc(&look, Role::Secondary, Ink::Text3, "this week"),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if previous > 0 {
        let change = current.saturating_sub(previous).saturating_mul(100) / previous;
        figure = figure.push(ui::tc(
            &look,
            Role::Secondary,
            if change >= 0 { Ink::Done } else { Ink::Text3 },
            format!("{}{change}%", if change >= 0 { "+" } else { "" }),
        ));
    }
    let average = match worked {
        0 => "—".to_string(),
        days => span_text(current / days),
    };
    let fact = |value: String, label: &'static str| {
        row![
            ui::t(&look, Role::Label, value),
            ui::tc(&look, Role::Secondary, Ink::Text3, label),
        ]
        .align_y(iced::Alignment::Center)
    };
    let facts = row![
        fact(average, " avg/day"),
        fact(streak(&daily, today).to_string(), "-day streak"),
    ]
    .spacing(ui::tokens::SP4);
    let most = daily.iter().copied().max().unwrap_or(0).max(1);
    let columns = daily
        .iter()
        .zip(WEEKDAYS)
        .enumerate()
        .map(|(at, (ms, label))| dash::ChartColumn {
            share: *ms as f32 / most as f32,
            label: label.to_string(),
            current: at == today,
        })
        .collect();
    body.push(row![figure, facts].spacing(ui::tokens::SP4).wrap())
        .push(dash::column_chart(&look, columns, WEEK_PX))
        .into()
}

/// The active time of each day of the report's week, and which of them is today.
fn daily_totals(report: &WorkReport, now: i64) -> ([i64; 7], usize) {
    let day = |at: i64| crate::home_day::day_start(report.start + at * DAY_MS + DAY_MS / 2);
    let mut daily = [0; 7];
    let mut today = 0;
    for (at, total) in daily.iter_mut().enumerate() {
        let from = day(at as i64);
        let to = day(at as i64 + 1).min(now);
        if from <= now {
            today = at;
            *total = period_total(report, from, to);
        }
    }
    (daily, today)
}

/// The days worked in a row up to today, not broken by a today with nothing yet.
fn streak(daily: &[i64; 7], today: usize) -> usize {
    let end = if daily[today] > 0 { today + 1 } else { today };
    daily[..end].iter().rev().take_while(|ms| **ms > 0).count()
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

pub(super) fn usage_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &app.home.usage_error {
        body = body.push(ui::card_failed(
            &look,
            error.clone(),
            Msg::HomeCard(HomeCardMsg::Reload),
        ));
    }
    match &app.home.usage {
        None if app.home.usage_error.is_none() => {
            body = body.push(ui::card_loading(&look, ui::Shape::Chart(BAR_PX)))
        }
        None => {}
        Some(usage) => body = usage_rows(body, usage, p),
    }
    body.into()
}

fn usage_rows(body: Column<'static, Msg>, usage: &HomeUsage, p: Palette) -> Column<'static, Msg> {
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

/// One column per hour of today across the card; the current hour is in the accent color.
fn hourly_chart(values: &[f64], current: usize, p: Palette) -> Element<'static, Msg> {
    let columns = bar_heights(values, 1.0)
        .into_iter()
        .enumerate()
        .map(|(hour, share)| dash::ChartColumn {
            share,
            label: if hour % 3 == 0 {
                format!("{hour:02}")
            } else {
                String::new()
            },
            current: hour == current,
        })
        .collect();
    dash::column_chart(&Look::new(p), columns, BAR_PX)
}
