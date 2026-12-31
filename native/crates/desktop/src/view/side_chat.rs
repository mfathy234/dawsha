//! The compact read-only conversation beside a pane.

use crate::app::{side_chat::SideChatMsg, App, Msg};
use crate::ui::{self, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, row, scrollable};
use iced::{Element, Length};

pub(super) fn panel<'a>(app: &'a App, session: SessionId, look: &Look) -> Option<Element<'a, Msg>> {
    let side = app.side_chats.open.get(&session)?;
    let mut turns = column![].spacing(ui::tokens::SP2);
    for turn in &side.turns {
        turns = turns.push(
            container(ui::t(look, Role::Body, turn.question.clone())).padding(ui::tokens::SP2),
        );
        if let Some(answer) = &turn.answer {
            turns = turns.push(match answer {
                Ok(text) => ui::t(look, Role::Body, text.clone()).into(),
                Err(reason) => ui::t(look, Role::Secondary, reason.clone()).into(),
            });
        } else {
            turns = turns.push(ui::t(look, Role::Secondary, "Working…"));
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
    let body = column![
        head,
        ui::t(
            look,
            Role::Secondary,
            "A copy of this conversation. It reads files and changes nothing. It uses your limits."
        ),
        scrollable(turns).height(Length::Fill)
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
