//! The limit cards on Home: one for each saved account, then Codex's and Antigravity's once they have a reading,
//! each with the window closest to its cap.

use crate::app::{App, Msg};
use crate::home_layout::Cell;
use crate::home_limits::{installed, LeadBar, LimitCard};
use crate::theme::Palette;
use crate::ui::{self, dash, BarSize, Ink, Level, Look, Role, Tone};
use iced::widget::{column, row, Column, Row};
use iced::{Element, Length};

use super::home_board::all_limits;
use super::home_marks::agent_mark;

/// From this many columns the cards sit side by side.
const SIDE_BY_SIDE: u16 = 5;

pub(super) fn limits_column(app: &App, cell: Cell, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let accounts = &app.panel.accounts;
    let cards = all_limits(app);
    let message = if let Some(error) = &accounts.error {
        Some((error.clone(), Ink::Danger))
    } else {
        match &accounts.view {
            None if cards.is_empty() => Some(("Reading limits…".to_string(), Ink::Text3)),
            Some(view) if !view.available && cards.is_empty() => Some((
                view.reason
                    .clone()
                    .unwrap_or_else(|| "Accounts are not available here.".to_string()),
                Ink::Text3,
            )),
            _ => None,
        }
    };
    let framed = !app.home.board.editing;
    let mut items: Vec<Element<'static, Msg>> = Vec::new();
    if let Some((words, ink)) = message {
        items.push(dash::plain_card(
            &look,
            framed,
            ui::tc(&look, Role::Secondary, ink, words),
        ));
    }
    let theme = app.settings.theme;
    // "In use" only says something when there is more than one account to tell apart.
    let several = accounts
        .view
        .as_ref()
        .is_some_and(|view| view.rows.len() > 1);
    items.extend(cards.iter().map(|item| {
        let mut item = item.clone();
        item.active &= several;
        account_card(&item, theme, framed, p)
    }));
    if items.is_empty() && installed().is_some() {
        items.push(dash::plain_card(
            &look,
            framed,
            ui::tc(
                &look,
                Role::Secondary,
                Ink::Text3,
                "No agents are installed.",
            ),
        ));
    } else if items.is_empty() {
        items.push(account_card(
            &LimitCard {
                name: "Claude Code".to_string(),
                active: false,
                needs_login: false,
                stale: false,
                lead: None,
            },
            theme,
            framed,
            p,
        ));
    }
    if cell.span >= SIDE_BY_SIDE {
        items
            .into_iter()
            .fold(Row::new().spacing(ui::tokens::SP4), |list, item| {
                list.push(item)
            })
            .height(Length::Fill)
            .into()
    } else {
        items
            .into_iter()
            .fold(Column::new().spacing(ui::tokens::SP4), |list, item| {
                list.push(item)
            })
            .into()
    }
}

fn kind_of(name: &str) -> crate::pane::Kind {
    match name {
        "Codex" => crate::pane::Kind::Codex,
        "Antigravity" => crate::pane::Kind::Antigravity,
        _ => crate::pane::Kind::Claude,
    }
}

fn account_card(
    item: &LimitCard,
    theme: crate::settings::Theme,
    framed: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut head = row![
        agent_mark(&look, kind_of(&item.name), theme),
        ui::fill_line(&look, Role::CardTitle, Ink::Text, item.name.clone())
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if let Some(lead) = &item.lead {
        head = head.push(ui::chip(&look, Tone::Accent, lead.label.clone()).size(ui::ChipSize::Sm));
    }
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
        None => column![
            row![
                ui::tc(&look, Role::Display, Ink::Text3, "No reading"),
                ui::tc(&look, Role::Secondary, Ink::Text3, " yet")
            ]
            .align_y(iced::Alignment::Center),
            dash::edged_bar(&look, Some(0.0), BarSize::Lg, Level::Normal, false),
        ]
        .spacing(ui::tokens::SP2)
        .into(),
    };
    dash::plain_card(&look, framed, column![head, body].spacing(6))
}

fn lead_view(lead: &LeadBar, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let reset = if lead.reset.is_empty() {
        String::new()
    } else {
        format!(" · {}", lead.reset.to_lowercase())
    };
    let value = f32::from(lead.percent.min(100)) / 100.0;
    column![
        row![
            ui::tc(
                &look,
                Role::Display,
                Ink::Text,
                format!("{}%", lead.percent)
            ),
            ui::fill_line(&look, Role::Secondary, Ink::Text3, format!(" used{reset}")),
        ]
        .align_y(iced::Alignment::Center),
        dash::edged_bar(&look, Some(value), BarSize::Lg, Level::of(value), false),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}
