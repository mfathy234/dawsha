//! The card for an agent's question: its header, the choices, a typed answer, and Send when one click is not enough.

use crate::app::{App, DockMsg, Msg};
use crate::chat_compose::{Ask, Pick, Question};
use crate::ui::{self, icons, Ink, Look, Role, Tone};
use dawsha_core::ids::SessionId;
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Element, Length};

/// The card grows with its questions as far as the window leaves room.
const ASK_HEIGHT: (f32, f32) = (240.0, 560.0);
/// The share of the window the questions may take, so the conversation they are about stays in view.
const ASK_SHARE: f32 = 0.5;

pub(super) fn card<'a>(
    app: &'a App,
    look: &Look,
    session: SessionId,
    ask: &'a Ask,
) -> Element<'a, Msg> {
    let screen = &app.chat.compose.screen;
    let sent = screen.answered.as_deref() == Some(ask.key.as_str());
    let mut blocks = Column::new().spacing(ui::tokens::SP4);
    for (at, question) in ask.questions.iter().enumerate() {
        let pick = screen.picks.get(at);
        blocks = blocks.push(block(look, session, ask, (at, question, pick), sent));
    }
    let mut footer = Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if sent {
        footer = footer.push(ui::tc(look, Role::Secondary, Ink::Text3, "Answer sent."));
    } else if !ask.immediate() {
        footer = footer.push(
            ui::btn(look, ui::Kind::Primary, "Send answers").on_press_maybe(
                ask.answered_by(&screen.picks)
                    .then(|| Msg::Dock(DockMsg::Send(session, ask.key.clone()))),
            ),
        );
    }
    footer = footer.push(Space::new().width(Length::Fill)).push(
        ui::btn(look, ui::Kind::Ghost, "Or answer in the terminal")
            .size(ui::Size::Sm)
            .on_press(Msg::Dock(DockMsg::ShowTerminal)),
    );
    let height = if super::chat::low(app) {
        // The whole card scrolls there.
        f32::INFINITY
    } else {
        (app.window.height * ASK_SHARE).clamp(ASK_HEIGHT.0, ASK_HEIGHT.1)
    };
    let blocks = container(blocks).padding(iced::Padding::ZERO.bottom(ui::tokens::SP2));
    let body = column![ui::scroll_fit(look, blocks, height), footer].spacing(ui::tokens::SP2);
    ui::card(look, body).width(Length::Fill).into()
}

fn block<'a>(
    look: &Look,
    session: SessionId,
    ask: &'a Ask,
    (at, question, pick): (usize, &'a Question, Option<&'a Pick>),
    sent: bool,
) -> Element<'a, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if !question.header.is_empty() {
        body = body.push(ui::chip(look, Tone::Neutral, ui::isolate(&question.header)));
    }
    body = body.push(ui::t(
        look,
        Role::CardTitle,
        ui::isolate(&question.question),
    ));
    if question.multi {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Choose any that apply",
        ));
    }
    let mut choices = Column::new().spacing(ui::tokens::SP_H);
    for option in &question.options {
        let chosen = pick.is_some_and(|p| p.numbers.contains(&option.number) && p.other.is_empty());
        let mut words = column![ui::t(look, Role::Label, ui::isolate(&option.label))];
        if !option.description.is_empty() {
            words = words.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                ui::isolate(&option.description),
            ));
        }
        let check = chosen.then(|| ui::icon(icons::CHECK, look.accent_ink));
        let face = row![
            container(ui::tc(
                look,
                Role::MonoSm,
                Ink::Text3,
                option.number.to_string()
            ))
            .width(Length::Fixed(ui::tokens::SP5)),
            words.width(Length::Fill),
        ]
        .push(check)
        .spacing(ui::tokens::SP2);
        let face = container(face).padding(ui::tokens::SP1);
        let message = if ask.immediate() {
            DockMsg::Answer(session, ask.key.clone(), option.number)
        } else {
            DockMsg::Toggle(at, option.number)
        };
        choices = choices.push(if sent {
            Element::from(face)
        } else {
            ui::press_row(look, face, chosen, Msg::Dock(message))
        });
    }
    body = body.push(choices);
    if question.other_number.is_some() && !sent {
        body = body.push(other(look, session, ask, at, pick));
    }
    body.into()
}

fn other<'a>(
    look: &Look,
    session: SessionId,
    ask: &Ask,
    at: usize,
    pick: Option<&Pick>,
) -> Element<'a, Msg> {
    let words = pick.map(|p| p.other.clone()).unwrap_or_default();
    let send = Msg::Dock(DockMsg::Send(session, ask.key.clone()));
    let empty = words.trim().is_empty();
    let field = ui::field(look, "Type your own answer", words)
        .on_input(move |text| Msg::Dock(DockMsg::Other(at, text)))
        .on_submit(send.clone());
    let button = ask
        .immediate()
        .then(|| ui::btn(look, ui::Kind::Primary, "Send").on_press_maybe((!empty).then_some(send)));
    row![field]
        .push(button.map(Element::from))
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .into()
}
