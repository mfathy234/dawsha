//! The Pull requests card on Home: the open pull request that leads, its checks, review and merge steps. Read-only.

use crate::app::{App, Msg};
use crate::home_pr::{number_text, pick_pull_request, pr_steps, subtitle, PrListed, StepState};
use crate::theme::Palette;
use crate::ui::{self, BarSize, Ink, Level, Look, Role, Tone};
use iced::widget::{column, row, Column, Container, Space};
use iced::{Element, Length};

use super::home::card;

pub(super) fn pr_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    match &app.home.pr {
        None => body = body.push(ui::empty_line(&look, "Reading pull requests…")),
        Some(load) => match pick_pull_request(&load.listed) {
            Some(listed) => body = body.push(pr_view(&look, listed)),
            None => {
                if let Some(error) = &load.error {
                    body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
                }
                body = body.push(ui::empty_line(
                    &look,
                    "No open pull request from your sessions.",
                ));
            }
        },
    }
    card("Pull requests", body, p)
}

fn pr_view(look: &Look, listed: &PrListed) -> Element<'static, Msg> {
    let steps = pr_steps(&listed.pr);
    let step = |label: &'static str, state: StepState| -> Element<'static, Msg> {
        let (value, level, tone) = match state {
            StepState::Ok => (Some(1.0), Level::Normal, Ink::Done),
            StepState::Active => (Some(0.5), Level::Normal, Ink::Accent),
            StepState::Fail => (Some(1.0), Level::Full, Ink::Danger),
            StepState::Todo => (Some(0.0), Level::Normal, Ink::Text3),
        };
        column![
            ui::bar(look, value, BarSize::Sm, level, false),
            ui::tc(look, Role::Caption, tone, label)
        ]
        .spacing(ui::tokens::SP1)
        .width(Length::Fill)
        .into()
    };
    column![
        row![
            ui::t(look, Role::CardTitle, listed.pr.title.clone()),
            Space::new().width(Length::Fill),
            ui::chip(look, Tone::Neutral, number_text(&listed.pr)).mono(),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
        ui::tc(look, Role::Secondary, Ink::Text3, subtitle(listed)),
        row![
            step("Checks", steps.checks),
            step("Review", steps.review),
            step("Merge", steps.merge)
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}
