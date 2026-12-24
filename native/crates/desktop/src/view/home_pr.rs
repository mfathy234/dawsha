//! The Pull request card on Home: the open pull request that leads, its checks, review and merge steps.

use crate::app::{App, HomeCardMsg, Msg};
use crate::home_pr::{number_text, pick_pull_request, pr_steps, subtitle, PrListed, StepState};
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

fn leading(app: &App) -> Option<&PrListed> {
    app.home
        .pr
        .as_ref()
        .and_then(|load| pick_pull_request(&load.listed))
}

pub(super) fn pr_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    leading(app)
        .map(|listed| {
            ui::chip(&Look::new(p), Tone::Neutral, number_text(&listed.pr))
                .mono()
                .into()
        })
        .into_iter()
        .collect()
}

pub(super) fn pr_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let Some(load) = &app.home.pr else {
        return ui::card_loading(&look, ui::Shape::Lines);
    };
    if let Some(listed) = leading(app) {
        return pr_view(&look, listed);
    }
    if let Some(error) = &load.error {
        return ui::card_failed(&look, error.clone(), Msg::HomeCard(HomeCardMsg::RetryPrs));
    }
    ui::empty_line(&look, "No open pull request from your sessions.")
}

fn step(state: StepState) -> dash::Step {
    match state {
        StepState::Ok => dash::Step::Done,
        StepState::Active => dash::Step::Active,
        StepState::Fail => dash::Step::Failed,
        StepState::Todo => dash::Step::Waiting,
    }
}

fn pr_view(look: &Look, listed: &PrListed) -> Element<'static, Msg> {
    let steps = pr_steps(&listed.pr);
    let name = |words: &'static str| ui::tc(look, Role::Caption, Ink::Text3, words);
    let facts = column![
        ui::fill_line(look, Role::CardTitle, Ink::Text, listed.pr.title.clone()),
        ui::fill_line(look, Role::Secondary, Ink::Text3, subtitle(listed)),
        row![
            dash::step_bar(look, step(steps.checks)),
            dash::step_bar(look, step(steps.review)),
            dash::step_bar(look, step(steps.merge)),
        ]
        .spacing(ui::tokens::SP2),
        row![
            name("Checks"),
            Space::new().width(Length::Fill),
            name("Review"),
            Space::new().width(Length::Fill),
            name("Merge"),
        ],
    ]
    .spacing(6);
    let mut body = column![dash::tinted_box(look, facts)].spacing(ui::tokens::SP2);
    if !listed.pr.url.is_empty() {
        body = body.push(
            ui::btn(look, Kind::Default, "Open")
                .size(ui::Size::Sm)
                .on_press(Msg::OpenExternal(listed.pr.url.clone())),
        );
    }
    body.into()
}
