//! The Tokens today card on Home: today's total, the spend and a column for each hour.

use crate::app::{App, HomeCardMsg, Msg};
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role};
use chrono::{Local, Timelike};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

const CHART_HEIGHT: f32 = 168.0;

/// The hours shown: from the first with any tokens to the hour after now, at least six, never past the day.
fn shown_hours(hourly: &[f64], now: usize) -> std::ops::RangeInclusive<usize> {
    let first = hourly.iter().position(|value| *value > 0.0).unwrap_or(now);
    let from = first.min(now.saturating_sub(5));
    let to = (now + 1).max(from + 5).min(23);
    from..=to
}

pub(super) fn tokens_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(error) = &app.home.usage_error {
        body = body.push(ui::card_failed(
            &look,
            error.clone(),
            Msg::HomeCard(HomeCardMsg::Reload),
        ));
    }
    let Some(usage) = &app.home.usage else {
        if app.home.usage_error.is_none() {
            body = body.push(ui::card_loading(&look, ui::Shape::Chart(CHART_HEIGHT)));
        }
        return body.into();
    };
    let total: f64 = usage.hourly.iter().sum();
    if total <= 0.0 {
        return body
            .push(ui::empty_line(&look, "No tokens used yet today."))
            .into();
    }
    let now = Local::now().hour() as usize;
    let tokens = |hour: usize| usage.hourly.get(hour).copied().unwrap_or(0.0);
    let hours = shown_hours(&usage.hourly, now);
    let peak = hours.clone().fold(*hours.start(), |best, hour| {
        if tokens(hour) > tokens(best) {
            hour
        } else {
            best
        }
    });
    let spend = usage
        .view
        .today
        .tiles
        .iter()
        .find(|tile| tile.label == "Spend")
        .map(|tile| tile.value.clone())
        .filter(|value| value.starts_with('$'))
        .map(|value| format!("{value} · "))
        .unwrap_or_default();
    let columns = hours
        .map(|hour| dash::ChartColumn {
            share: (tokens(hour) / tokens(peak).max(1.0)) as f32,
            label: if hour % 3 == 0 || hour == now {
                format!("{hour:02}")
            } else {
                String::new()
            },
            current: hour == now,
        })
        .collect();
    body = body.push(
        row![
            ui::t(&look, Role::Display, crate::format::format_tokens(total)),
            ui::tc(
                &look,
                Role::Secondary,
                Ink::Text3,
                format!("{spend}peak {peak:02}:00")
            )
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center),
    );
    body.push(column![dash::column_chart(&look, columns, CHART_HEIGHT)].width(Length::Fill))
        .into()
}
