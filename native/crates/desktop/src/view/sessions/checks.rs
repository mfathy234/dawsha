//! The Side panel's Checks tab: what can check the project, and how the checks went after the session's last reply.

use crate::app::turns::{Offer, TurnMsg};
use crate::app::{App, Msg};
use crate::check_finder::CheckKind;
use crate::pane::Pane;
use crate::turns_state::{CardKey, Checks};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use dawsha_turns::checks::{format_seconds, CheckResult, CheckStatus};
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Alignment, Element, Length};

fn latest(app: &App, session: SessionId) -> Option<(&CardKey, &Checks)> {
    let key = app.turns.latest_checks.get(&session)?;
    let checks = app.turns.cards.get(key)?.checks.as_ref()?;
    (!checks.results.is_empty()).then_some((key, checks))
}

pub(super) fn running(app: &App, session: SessionId) -> bool {
    latest(app, session).is_some_and(|(_, checks)| !crate::app::turns::finished(checks))
}

pub(super) fn checks<'a>(app: &'a App, pane: &Pane, look: &Look) -> Element<'a, Msg> {
    let own = ui::card_raised(look, automatic(app, pane, look)).width(Length::Fill);
    Column::new()
        .spacing(ui::tokens::SP2)
        .push(own)
        .push(super::tried::card(app, pane, look))
        .into()
}

fn automatic<'a>(app: &'a App, pane: &Pane, look: &Look) -> Element<'a, Msg> {
    let session = pane.snapshot.session;
    if let Some((key, checks)) = latest(app, session) {
        return results(app, session, key, checks, look);
    }
    if let Some(offer) = &app.turns.offer {
        return offered(offer, look);
    }
    let mut body = column![
        ui::empty_line(look, "No checks ran after the last reply."),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Pick the checks to run from the project's menu, Checks…"
        ),
    ]
    .spacing(ui::tokens::SP1);
    if let Some(again) = again(app, session, look) {
        body = body.push(again);
    }
    body.into()
}

fn again<'a>(app: &App, session: SessionId, look: &Look) -> Option<Element<'a, Msg>> {
    crate::app::turns::rerun_key(app, session).map(|key| {
        ui::btn(look, Kind::Default, "Run again")
            .size(ui::Size::Sm)
            .on_press(Msg::Turn(TurnMsg::ChecksAgain(key)))
            .into()
    })
}

/// "Check the work after each reply", with what was found in the project.
fn offered<'a>(offer: &Offer, look: &Look) -> Element<'a, Msg> {
    let mut body = column![ui::line(
        look,
        Role::CardTitle,
        Ink::Text,
        "Check the work after each reply"
    )]
    .spacing(ui::tokens::SP3);
    let Some(found) = &offer.checks else {
        return body
            .push(ui::empty_line(look, "Looking at the project…"))
            .into();
    };
    if found.is_empty() {
        return body
            .push(ui::tc(
                look,
                Role::Body,
                Ink::Text2,
                "No build, test or lint commands were found in this project. Add your own from the project's menu, \
                 Checks…",
            ))
            .into();
    }
    body = body.push(ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        "Dawsha runs these commands by itself and sends failures back to the agent. Found in this project:",
    ));
    for (check, ticked) in found {
        let id = check.command.id.clone();
        let mark = ui::check(look, check.kind.label(), *ticked, move |on| {
            Msg::Turn(TurnMsg::FoundTick(id.clone(), on))
        });
        let command = ui::fit_text(&check.command.display, 30);
        body = body.push(
            row![
                mark,
                Space::new().width(Length::Fill),
                ui::chip(look, ui::Tone::Neutral, command).mono(),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
        );
    }
    let ready = found.iter().any(|(_, ticked)| *ticked);
    let mut use_them = ui::btn(look, Kind::Primary, "Use these checks");
    if ready {
        use_them = use_them.on_press(Msg::Turn(TurnMsg::FoundUse));
    }
    body.push(container(use_them)).into()
}

/// The name a result goes by: what kind of check its command is, or the command.
fn name_of(result: &CheckResult) -> String {
    CheckKind::of(&result.display).map_or_else(
        || ui::fit_text(&result.display, 30),
        |kind| kind.label().to_string(),
    )
}

fn result_row<'a>(look: &Look, key: &CardKey, result: &CheckResult) -> Element<'a, Msg> {
    let mark = match result.status {
        CheckStatus::Queued => ui::icon_ink(look, icons::CIRCLE, ui::tokens::ICON_SM, Ink::Text3),
        CheckStatus::Running => ui::spinner::spinner(look),
        CheckStatus::Passed => ui::icon_ink(look, icons::CHECK, ui::tokens::ICON_SM, Ink::Done),
        CheckStatus::Failed => ui::icon_ink(look, icons::CLOSE, ui::tokens::ICON_SM, Ink::Danger),
    };
    let mut words = name_of(result);
    if result.status == CheckStatus::Failed && !result.counts.is_empty() {
        words = format!("{words}, {}", result.counts.replace(" failed", " fail"));
    }
    let end: Element<'a, Msg> = match result.status {
        CheckStatus::Queued => ui::line(look, Role::Caption, Ink::Text3, "waiting").into(),
        CheckStatus::Running => ui::line(look, Role::Caption, Ink::Text3, "running…").into(),
        CheckStatus::Passed => {
            let time = if result.seconds < 59.5 {
                format!("{:.0} s", result.seconds.max(0.0))
            } else {
                format_seconds(result.seconds)
            };
            ui::line(look, Role::Body, Ink::Text, time).into()
        }
        CheckStatus::Failed => ui::btn(look, Kind::Ghost, "Show")
            .size(ui::Size::Sm)
            .on_press(Msg::Turn(TurnMsg::ShowOutput(Some(key.clone()))))
            .into(),
    };
    row![
        mark,
        container(ui::tc(look, Role::Body, Ink::Text, words)).width(Length::Fill),
        end,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn results<'a>(
    app: &'a App,
    session: SessionId,
    key: &CardKey,
    checks: &Checks,
    look: &Look,
) -> Element<'a, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP3).push(ui::line(
        look,
        Role::CardTitle,
        Ink::Text,
        "After the last reply",
    ));
    body = body.extend(
        checks
            .results
            .iter()
            .map(|result| result_row(look, key, result)),
    );
    let mut actions = Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let failed = checks
        .results
        .iter()
        .any(|result| result.status == CheckStatus::Failed);
    if failed && crate::app::turns::finished(checks) {
        if checks.sent {
            actions = actions.push(ui::line(
                look,
                Role::Secondary,
                Ink::Text3,
                "Sent to the agent",
            ));
        } else {
            actions = actions.push(
                ui::btn(look, Kind::Primary, "Send to the agent")
                    .on_press(Msg::Turn(TurnMsg::SendFailures(key.clone()))),
            );
        }
    }
    if let Some(again) = again(app, session, look) {
        actions = actions.push(again);
    }
    body.push(actions).into()
}
