//! An approval in the chat: what is asked for, in full, and the answers. Nothing here has a key.

use crate::app::{DockMsg, Msg, Permit};
use crate::chat_compose::Permission;
use crate::ui::{self, Ink, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, Row};
use iced::Element;

const ASKED_HEIGHT: f32 = 200.0;

pub(super) fn card(
    look: &Look,
    session: SessionId,
    name: &str,
    asked: &Permission,
) -> Element<'static, Msg> {
    let answer = |choice| Msg::Dock(DockMsg::Permit(session, asked.text.clone(), choice));
    let choice = |kind, label: &'static str, press: Option<Msg>| {
        ui::btn(look, kind, label)
            .consent((session.0, asked.text.as_str()))
            .size(ui::Size::Sm)
            .on_press_maybe(press)
    };
    let mut actions = Row::new().spacing(ui::tokens::SP2).push(choice(
        ui::Kind::Primary,
        "Allow",
        asked.allow.then(|| answer(Permit::Allow)),
    ));
    if asked.always.is_some() {
        let always = Some(answer(Permit::Always));
        actions = actions.push(choice(ui::Kind::Default, "Allow always", always));
    }
    let deny = Some(answer(Permit::Deny));
    actions = actions
        .push(choice(ui::Kind::Ghost, "Deny", deny))
        .push(choice(
            ui::Kind::Ghost,
            "Show terminal",
            Some(Msg::Dock(DockMsg::ShowTerminal)),
        ));
    let title = format!("{name} is asking to proceed · {}", asked.tool);
    let mut body = column![
        ui::t(look, Role::CardTitle, title),
        ui::scroll_fit(
            look,
            ui::t(look, Role::MonoSm, asked.text.clone()),
            ASKED_HEIGHT
        ),
    ]
    .spacing(ui::tokens::SP2);
    if !asked.allow {
        let words = "Another choice is highlighted in the terminal. Allow it there.";
        body = body.push(ui::tc(look, Role::Caption, Ink::Text3, words));
    }
    ui::card(look, body.push(actions.wrap()))
        .width(iced::Length::Fill)
        .into()
}
