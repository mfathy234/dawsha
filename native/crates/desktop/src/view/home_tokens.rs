//! The Tokens today card on Home: today's total, the spend and a column for each hour.

use crate::app::{App, HomeCardMsg, Msg};
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role};
use chrono::{Local, Timelike};
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// The hours a day of work covers; tokens outside them widen the chart.
const FIRST_HOUR: usize = 8;
const LAST_HOUR: usize = 22;
/// From this width the total stands beside the columns.
const BESIDE: f32 = 480.0;
/// The gap to the next card, the card's head, the space under the chart and the labels under the columns.
const AROUND: f32 = 120.0;
/// The total over its peak, when it stands above the columns.
const TOTAL: f32 = 56.0;
const LEAST_CHART: f32 = 72.0;
const MOST_CHART: f32 = 200.0;

/// The hours shown: 08 to 22, and any other hour with tokens or that is now.
fn shown_hours(hourly: &[f64], now: usize) -> std::ops::RangeInclusive<usize> {
    let used = |value: &f64| *value > 0.0;
    let first = hourly.iter().position(used).unwrap_or(now);
    let last = hourly.iter().rposition(used).unwrap_or(now);
    first.min(now).min(FIRST_HOUR)..=last.max(now).clamp(LAST_HOUR, 23)
}

/// `height` is the card's, which the columns grow into; a `wide` card always has room for the total beside them.
pub(super) fn tokens_body(app: &App, height: f32, wide: bool, p: Palette) -> Element<'static, Msg> {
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
            body = body.push(ui::card_loading(&look, ui::Shape::Chart(LEAST_CHART)));
        }
        return body.into();
    };
    let total: f64 = usage.hourly.iter().sum();
    if total <= 0.0 {
        return body
            .push(ui::empty_line(&look, "No tokens used yet today."))
            .into();
    }
    let tokens = |hour: usize| usage.hourly.get(hour).copied().unwrap_or(0.0);
    let hours = shown_hours(&usage.hourly, Local::now().hour() as usize);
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
    let columns: Vec<(f32, usize)> = hours
        .map(|hour| ((tokens(hour) / tokens(peak).max(1.0)) as f32, hour))
        .collect();
    let amount = crate::format::format_tokens(total);
    let note = format!("{spend}peak {peak:02}:00");
    body.push(chart(look, amount, note, (columns, peak), (height, wide)))
        .into()
}

fn chart(
    look: Look,
    amount: String,
    note: String,
    (hours, peak): (Vec<(f32, usize)>, usize),
    (height, wide): (f32, bool),
) -> Element<'static, Msg> {
    let tall = (height - AROUND).clamp(LEAST_CHART, MOST_CHART);
    let stacked = (height - AROUND - TOTAL).clamp(LEAST_CHART, MOST_CHART);
    iced::widget::responsive(move |size| {
        let beside = size.width >= BESIDE;
        let columns = hours
            .iter()
            .map(|&(share, hour)| dash::ChartColumn {
                share,
                label: format!("{hour:02}"),
                peak: hour == peak,
            })
            .collect();
        let total = column![
            ui::t(&look, Role::Display, amount.clone()),
            ui::tc(&look, Role::Secondary, Ink::Text3, note.clone())
        ];
        if beside {
            row![
                total,
                container(dash::column_chart(&look, columns, tall)).width(Length::Fill)
            ]
            .spacing(ui::tokens::SP6)
            .align_y(iced::Alignment::End)
            .into()
        } else {
            column![total, dash::column_chart(&look, columns, stacked)]
                .spacing(ui::tokens::SP2)
                .into()
        }
    })
    .height(Length::Fixed(
        (height - AROUND + 24.0).max(LEAST_CHART + if wide { 24.0 } else { TOTAL + 32.0 }),
    ))
    .into()
}
