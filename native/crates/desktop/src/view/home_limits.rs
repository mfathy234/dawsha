//! The Limits card on Home: each saved account's lead limit window as a bar, read from the accounts the window keeps, then Codex's
//! and Antigravity's the same way once they have a reading.

use crate::app::{App, Msg};
use crate::home_limits::{agent_cards, limit_cards, LeadBar, LimitCard};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role, Tile, Tone};
use iced::widget::{column, row, Column, Container, Space};
use iced::{Element, Length};

use super::home::card;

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
    let look = Look::new(p);
    let accounts = &app.panel.accounts;
    if let Some(error) = &accounts.error {
        return column![ui::tc(&look, Role::Secondary, Ink::Danger, error.clone())];
    }
    let say = |words: String| column![ui::empty_line(&look, words)];
    match &accounts.view {
        None => say("Reading limits…".to_string()),
        Some(view) if !view.available => say(view
            .reason
            .clone()
            .unwrap_or_else(|| "Accounts are not available here.".to_string())),
        Some(view) if view.rows.is_empty() => say("No accounts are saved yet.".to_string()),
        Some(view) => {
            let cards = limit_cards(view, now_millis());
            cards.iter().fold(Column::new().spacing(8), |list, item| {
                list.push(account_card(item, p))
            })
        }
    }
}

fn account_card(item: &LimitCard, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut head = row![ui::t(&look, Role::CardTitle, item.name.clone())]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if item.active {
        head = head.push(ui::chip(&look, Tone::Accent, "In use").size(ui::ChipSize::Sm));
    }
    if item.needs_login {
        head = head.push(ui::chip(&look, Tone::Error, "Sign in again").size(ui::ChipSize::Sm));
    }
    if item.stale {
        head = head.push(ui::chip(&look, Tone::Muted, "stale").size(ui::ChipSize::Sm));
    }
    let body = match &item.lead {
        Some(lead) => lead_view(lead, p),
        None => ui::empty_line(&look, "No reading yet"),
    };
    ui::tile(
        &look,
        Tile::Raised,
        column![head, body].spacing(ui::tokens::SP2),
    )
    .width(Length::Fill)
    .into()
}

fn lead_view(lead: &LeadBar, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let reset = if lead.reset.is_empty() {
        String::new()
    } else {
        format!(" · {}", lead.reset)
    };
    column![
        row![
            ui::t(&look, Role::SectionTitle, format!("{}%", lead.percent)),
            ui::tc(&look, Role::Caption, Ink::Text3, format!(" used{reset}")),
            Space::new().width(Length::Fill),
            ui::chip(&look, Tone::Neutral, lead.label.clone()).size(ui::ChipSize::Sm),
        ]
        .align_y(iced::Alignment::Center),
        stripe(lead.percent, p),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

/// A thin bar filled to the used share; the rest of the track stays in the well colour.
pub(super) fn stripe(percent: u8, p: Palette) -> Element<'static, Msg> {
    let value = f32::from(percent.min(100)) / 100.0;
    crate::ui::bar(
        &crate::ui::Look::new(p),
        Some(value),
        crate::ui::BarSize::Sm,
        crate::ui::Level::of(value),
        false,
    )
}
