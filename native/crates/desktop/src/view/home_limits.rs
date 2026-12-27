//! The limit cards on Home: one for each saved account, then Codex's and Antigravity's once they have a reading,
//! each with the window closest to its cap.

use crate::app::{App, HomeCardMsg, Msg};
use crate::home_layout::Cell;
use crate::home_limits::{installed, LeadBar, LimitCard};
use crate::theme::Palette;
use crate::ui::{self, dash, BarSize, Ink, Level, Look, Role, Tone};
use iced::widget::{column, row, Column, Row, Space};
use iced::{Element, Length};

use super::home_board::all_limits;
use super::home_marks::agent_mark;

/// From this many columns the cards sit side by side.
const SIDE_BY_SIDE: u16 = 5;

pub(super) fn side_by_side(cell: Cell) -> bool {
    cell.span >= SIDE_BY_SIDE
}

/// The limit cards, filling the cell or, when `natural`, only as high as they are.
pub(super) fn limits_column(
    app: &App,
    cell: Cell,
    natural: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let accounts = &app.panel.accounts;
    let cards = all_limits(app);
    let framed = !app.home.board.editing;
    let mut items: Vec<Element<'static, Msg>> = Vec::new();
    if let Some(error) = &accounts.error {
        let failed = ui::card_failed(
            &look,
            error.clone(),
            Msg::HomeCard(HomeCardMsg::RetryLimits),
        );
        items.push(dash::plain_card(&look, framed, failed));
    } else if cards.is_empty() {
        match &accounts.view {
            None => {
                let waiting = column![
                    ui::t(&look, Role::CardTitle, "Limits"),
                    ui::card_loading(&look, ui::Shape::Lines),
                ]
                .spacing(ui::tokens::SP2);
                items.push(dash::plain_card(&look, framed, waiting));
            }
            Some(view) if !view.available => {
                let reason = view
                    .reason
                    .clone()
                    .unwrap_or_else(|| "Accounts are not available here.".to_string());
                items.push(dash::plain_card(
                    &look,
                    framed,
                    ui::tc(&look, Role::Secondary, Ink::Text3, reason),
                ));
            }
            Some(_) => {}
        }
    }
    let theme = app.settings.theme;
    // "In use" only says something when there is more than one account to tell apart.
    let several = accounts
        .view
        .as_ref()
        .is_some_and(|view| view.rows.len() > 1);
    let under = side_by_side(cell);
    items.extend(cards.iter().map(|item| {
        let mut item = item.clone();
        item.active &= several;
        account_card(&item, theme, framed, under, natural, p)
    }));
    if items.is_empty() && installed().is_some() {
        items.push(dash::plain_card(
            &look,
            framed,
            column![
                ui::t(&look, Role::CardTitle, "Limits"),
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Text3,
                    "No agents are installed.",
                )
            ]
            .spacing(ui::tokens::SP3)
            .height(Length::Fill),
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
            under,
            natural,
            p,
        ));
    }
    if side_by_side(cell) {
        items
            .into_iter()
            .fold(Row::new().spacing(ui::tokens::SP4), |list, item| {
                list.push(item)
            })
            .height(if natural {
                Length::Shrink
            } else {
                Length::Fill
            })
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
    under: bool,
    natural: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let head = card_head(item, theme, p);
    let gap = if natural {
        ui::tokens::SP2
    } else {
        ui::tokens::SP4
    };
    let body = match &item.lead {
        Some(lead) => lead_view(lead, under, gap, p),
        None => column![
            row![
                ui::tc(&look, Role::Display, Ink::Text3, "No reading"),
                ui::tc(&look, Role::Secondary, Ink::Text3, " yet")
            ]
            .align_y(iced::Alignment::Center),
            ui::bar(&look, None, BarSize::Md, Level::Normal, false),
        ]
        .spacing(ui::tokens::SP2)
        .into(),
    };
    if natural {
        let content = column![head, body].spacing(ui::tokens::SP2);
        dash::fit_card(&look, framed, content)
    } else {
        // The name at the top and the bar at the bottom, however high the card is.
        let content = column![head, Space::new().height(Length::Fill), body].height(Length::Fill);
        dash::plain_card(&look, framed, content)
    }
}

/// The agent, the account's name and the window it shows; what else there is to say on the line under them.
fn card_head(item: &LimitCard, theme: crate::settings::Theme, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let chip = |tone, words: String| ui::chip(&look, tone, words).size(ui::ChipSize::Sm);
    let name = row![
        agent_mark(&look, kind_of(&item.name), theme),
        ui::fill_line(&look, Role::SectionTitle, Ink::Text, item.name.clone())
    ]
    .push(
        item.lead
            .as_ref()
            .map(|lead| chip(Tone::Neutral, lead.label.clone())),
    )
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let states: Vec<_> = [
        (item.active, Tone::Accent, "In use"),
        (item.needs_login, Tone::Error, "Sign in again"),
        (item.stale, Tone::Muted, "stale"),
    ]
    .into_iter()
    .filter(|(on, ..)| *on)
    .map(|(_, tone, words)| chip(tone, words.to_string()).into())
    .collect();
    let states = (!states.is_empty()).then(|| Row::with_children(states).spacing(ui::tokens::SP1));
    column![name].push(states).spacing(ui::tokens::SP2).into()
}

/// The share used and when it resets: beside the number in a stacked card, under it in cards side by side, so
/// that all of them read alike.
fn used(percent: String, words: String, under: bool, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let number = ui::tc(&look, Role::Display, Ink::Text, percent);
    if under {
        let words = words.trim_start().to_string();
        column![
            number,
            ui::fill_line(&look, Role::Secondary, Ink::Text3, words)
        ]
        .into()
    } else {
        row![
            number,
            ui::fill_line(&look, Role::Secondary, Ink::Text3, words)
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::End)
        .into()
    }
}

fn lead_view(lead: &LeadBar, under: bool, gap: f32, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let reset = if lead.reset.is_empty() {
        String::new()
    } else {
        format!(" · {}", lead.reset.to_lowercase())
    };
    let value = f32::from(lead.percent.min(100)) / 100.0;
    column![
        used(
            format!("{}%", lead.percent),
            format!("used{reset}"),
            under,
            p
        ),
        ui::bar(&look, Some(value), BarSize::Md, Level::of(value), false),
    ]
    .spacing(gap)
    .into()
}
