//! The Pull requests card on Home: the open pull request that leads, its checks, review and merge steps. Read-only.

use crate::app::{App, Msg};
use crate::home_pr::{
    number_text, pick_pull_request, pr_steps, subtitle, PrListed, PrSteps, StepState,
};
use crate::theme::Palette;
use crate::view::panel::note;
use crate::view::widgets::{bold, surface};
use iced::widget::{column, container, row, text, Column, Container, Space};
use iced::{Color, Element, Length};

use super::home::{card, chip};

pub(super) fn pr_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let mut body = Column::new().spacing(10);
    match &app.home.pr {
        None => body = body.push(note("Reading pull requests…", p)),
        Some(load) => match pick_pull_request(&load.listed) {
            Some(listed) => body = body.push(pr_view(listed, p)),
            None => {
                if let Some(error) = &load.error {
                    body = body.push(text(error.clone()).size(12).color(p.err));
                }
                body = body.push(note("No open pull request from your sessions.", p));
            }
        },
    }
    card("Pull requests", body, p)
}

fn pr_view(listed: &PrListed, p: Palette) -> Element<'static, Msg> {
    let steps = pr_steps(&listed.pr);
    column![
        row![
            text(listed.pr.title.clone())
                .size(13)
                .font(bold())
                .color(p.text),
            Space::new().width(Length::Fill),
            chip(number_text(&listed.pr), p.text2, p),
        ]
        .align_y(iced::Alignment::Center),
        text(subtitle(listed)).size(11).color(p.text3),
        steps_view(steps, p),
        row![
            text("Checks").size(10).color(p.text3),
            text("Review").size(10).color(p.text3),
            text("Merge").size(10).color(p.text3),
        ]
        .spacing(6),
    ]
    .spacing(6)
    .into()
}

fn steps_view(steps: PrSteps, p: Palette) -> Element<'static, Msg> {
    row![
        step_bar(steps.checks, p),
        step_bar(steps.review, p),
        step_bar(steps.merge, p),
    ]
    .spacing(6)
    .into()
}

fn step_bar(state: StepState, p: Palette) -> Element<'static, Msg> {
    let color = step_color(state, p);
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(6.0))
        .style(move |_| surface(color, None))
        .into()
}

fn step_color(state: StepState, p: Palette) -> Color {
    match state {
        StepState::Ok => p.working,
        StepState::Active => p.accent,
        StepState::Fail => p.err,
        StepState::Todo => p.line,
    }
}
