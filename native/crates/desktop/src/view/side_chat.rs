//! The compact read-only conversation beside a pane.

use crate::app::{side_chat::SideChatMsg, App, Msg};
use crate::ui::{self, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, row, scrollable};
use iced::{Element, Length};

pub(super) fn panel<'a>(app: &'a App, session: SessionId, look: &Look) -> Option<Element<'a, Msg>> {
    let side = app.side_chats.open.get(&session)?;
    let mut turns = column![].spacing(ui::tokens::SP2);
    for (index, turn) in side.turns.iter().enumerate() {
        turns = turns.push(
            container(ui::t(look, Role::Body, turn.question.clone())).padding(ui::tokens::SP2),
        );
        if let Some(answer) = &turn.answer {
            turns = turns.push(match answer {
                Ok(text) => ui::t(look, Role::Body, text.clone()).into(),
                Err(reason) => ui::t(look, Role::Secondary, reason.clone()).into(),
            });
            if answer.is_ok() {
                turns = turns.push(
                    row![
                        ui::btn(look, Kind::Ghost, "Add to the session")
                            .on_press(Msg::SideChat(SideChatMsg::Add(session, index))),
                        ui::btn(look, Kind::Ghost, "Copy")
                            .on_press(Msg::SideChat(SideChatMsg::Copy(session, index)))
                    ]
                    .spacing(ui::tokens::SP1),
                );
            }
        } else {
            turns = turns.push(
                row![
                    ui::t(look, Role::Secondary, "Working…"),
                    ui::btn(look, Kind::Ghost, "Stop")
                        .on_press(Msg::SideChat(SideChatMsg::Stop(session)))
                ]
                .spacing(ui::tokens::SP1),
            );
        }
        if let Some(Err(_)) = &turn.answer {
            turns = turns.push(
                ui::btn(look, Kind::Ghost, "Try again")
                    .on_press(Msg::SideChat(SideChatMsg::Retry(session, index))),
            );
        }
    }
    if side.turns.is_empty() {
        turns = turns.push(ui::t(
            look,
            Role::Secondary,
            "Ask something about this session.",
        ));
    }
    let head = row![
        ui::t(look, Role::CardTitle, "Side chat"),
        iced::widget::Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "×").on_press(Msg::SideChat(SideChatMsg::Close(session)))
    ]
    .spacing(ui::tokens::SP2);
    let tools: Element<'a, Msg> = ui::btn(look, Kind::Primary, "Send")
        .on_press(Msg::SideChat(SideChatMsg::Send(session)))
        .into();
    let composer = ui::composer(
        look,
        &side.draft,
        iced::widget::Id::new(format!("side-chat-{}", session.0)),
        "Ask on the side".into(),
        true,
        140.0,
        move |action| Msg::SideChat(SideChatMsg::Edit(session, action)),
        move |press| {
            (matches!(
                press.key,
                iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
            ) && !press.modifiers.shift())
            .then_some(Msg::SideChat(SideChatMsg::Send(session)))
        },
        tools,
        false,
    );
    let body = column![
        head,
        ui::t(
            look,
            Role::Secondary,
            "A copy of this conversation. It reads files and changes nothing. It uses your limits."
        ),
        scrollable(turns).height(Length::Fill),
        composer
    ]
    .spacing(ui::tokens::SP2);
    Some(
        container(body)
            .padding(ui::tokens::SP3)
            .width(Length::Fixed(side.width))
            .height(Length::Fill)
            .into(),
    )
}
