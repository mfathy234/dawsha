//! The Limits card on Home: each saved account's lead limit window as a bar, read from the accounts the window keeps, then Codex's
//! and Antigravity's the same way once they have a reading.

use crate::app::{App, Msg};
use crate::home_limits::{agent_cards, limit_cards, LeadBar, LimitCard};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::view::panel::note;
use crate::view::widgets::{bold, surface};
use iced::widget::{column, container, row, text, Column, Container, Space};
use iced::{Element, Length};

use super::home::{card, chip, rounded};

const STRIPE_HEIGHT: f32 = 6.0;

pub(super) fn limits_card(app: &App, p: Palette) -> Container<'static, Msg> {
    card("Limits", limits_body(app, p), p)
}

fn limits_body(app: &App, p: Palette) -> Column<'static, Msg> {
    let agents = agent_cards(app.other_limits.known.as_ref(), now_millis());
    agents.iter().fold(
        Column::new().spacing(8).push(accounts_body(app, p)),
        |list, item| list.push(account_card(item, p)),
    )
}

fn accounts_body(app: &App, p: Palette) -> Column<'static, Msg> {
    let accounts = &app.panel.accounts;
    if let Some(error) = &accounts.error {
        return column![text(error.clone()).size(12).color(p.err)];
    }
    match &accounts.view {
        None => note("Reading limits…", p),
        Some(view) if !view.available => note(
            view.reason
                .clone()
                .unwrap_or_else(|| "Accounts are not available here.".to_string()),
            p,
        ),
        Some(view) if view.rows.is_empty() => note("No accounts are saved yet.", p),
        Some(view) => {
            let cards = limit_cards(view, now_millis());
            cards.iter().fold(Column::new().spacing(8), |list, item| {
                list.push(account_card(item, p))
            })
        }
    }
}

fn account_card(item: &LimitCard, p: Palette) -> Element<'static, Msg> {
    let mut head = row![text(item.name.clone()).size(13).font(bold()).color(p.text)]
        .spacing(8)
        .align_y(iced::Alignment::Center);
    if item.active {
        head = head.push(chip("In use".to_string(), p.accent, p));
    }
    if item.needs_login {
        head = head.push(chip("Sign in again".to_string(), p.err, p));
    }
    if item.stale {
        head = head.push(chip("stale".to_string(), p.text3, p));
    }
    let body = match &item.lead {
        Some(lead) => lead_view(lead, p),
        None => note("No reading yet", p).into(),
    };
    container(column![head, body].spacing(6))
        .padding(10)
        .width(Length::Fill)
        .style(move |_| surface(p.raised, Some(rounded(p.line))))
        .into()
}

fn lead_view(lead: &LeadBar, p: Palette) -> Element<'static, Msg> {
    let reset = if lead.reset.is_empty() {
        String::new()
    } else {
        format!(" · {}", lead.reset)
    };
    column![
        row![
            text(format!("{}%", lead.percent))
                .size(16)
                .font(bold())
                .color(p.text),
            text(format!(" used{reset}")).size(11).color(p.text3),
            Space::new().width(Length::Fill),
            chip(lead.label.clone(), p.text2, p),
        ]
        .align_y(iced::Alignment::Center),
        stripe(lead.percent, p),
    ]
    .spacing(6)
    .into()
}

/// A thin bar filled to the used share; the rest of the track stays in the well colour.
pub(super) fn stripe(percent: u8, p: Palette) -> Element<'static, Msg> {
    let filled = u16::from(percent.min(100));
    let rest = 100 - filled;
    let fill = |portion: u16, color| -> Element<'static, Msg> {
        container(Space::new())
            .width(Length::FillPortion(portion))
            .height(Length::Fixed(STRIPE_HEIGHT))
            .style(move |_| surface(color, None))
            .into()
    };
    match (filled, rest) {
        (0, _) => container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(STRIPE_HEIGHT))
            .style(move |_| surface(p.well, None))
            .into(),
        (_, 0) => fill(100, p.working),
        _ => row![fill(filled, p.working), fill(rest, p.well)].into(),
    }
}
