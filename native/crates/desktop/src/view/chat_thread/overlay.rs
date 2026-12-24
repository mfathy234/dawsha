//! What sits with the thread but is not a message: find's bar and the line of an agent at work.

use super::{msg, Draw};
use crate::app::chat_view::ChatViewMsg;
use crate::app::{App, Msg};
use crate::chat_select::SelectMsg;
use crate::ui::{self, chat_rows, Ink, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{container, row};
use iced::Element;

pub(super) fn find_bar(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let find = app.chat.view.find.as_ref()?;
    let count = match (find.query.trim().is_empty(), find.found.len()) {
        (true, _) => String::new(),
        (false, 0) => "0 of 0".into(),
        (false, total) => format!("{} of {total}", find.current + 1),
    };
    let input = ui::field(look, "Find", find.query.clone())
        .id(crate::app::chat_view::find_id(
            app.chat
                .selected()
                .unwrap_or(dawsha_core::ids::SessionId(0)),
        ))
        .on_input(|query| msg(ChatViewMsg::FindText(query)))
        .on_submit(msg(ChatViewMsg::FindStep(1)));
    let bar = chat_rows::find_bar(
        look,
        input,
        count,
        (
            msg(ChatViewMsg::FindStep(-1)),
            msg(ChatViewMsg::FindStep(1)),
            msg(ChatViewMsg::FindClose),
        ),
    );
    Some(ui::on_escape(bar, msg(ChatViewMsg::FindClose)))
}

/// "Working · 3m" and how to stop it, while the agent works.
pub(super) fn working_line(draw: &Draw<'_>) -> Option<Element<'static, Msg>> {
    let session = draw.app.chat.active_session()?;
    if !crate::app::chat_view::working(draw.app, session) {
        return None;
    }
    let asked = draw
        .turns
        .iter()
        .rev()
        .filter_map(|turn| *turn)
        .find(|turn| turn.role == "user")
        .and_then(|turn| turn.at);
    let minutes = asked.map_or(0, |at| (crate::services::now_millis() - at) / 60_000);
    let words = match minutes {
        1..=59 => format!("Working · {minutes}m"),
        60.. => format!("Working · {}h {}m", minutes / 60, minutes % 60),
        _ => "Working".into(),
    };
    let line = row![
        ui::spinner::spinner(&draw.look),
        ui::line(&draw.look, Role::Body, Ink::Text2, words),
        ui::line(&draw.look, Role::Secondary, Ink::Text3, "Esc to interrupt"),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    Some(line.into())
}

/// The right-click menu of the thread's selection, at the pointer.
pub(super) fn copy_menu<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let at = app.chat.view.select.menu?;
    let copy = crate::app::chat_select::msg(SelectMsg::Copy);
    let card = chat_rows::selection_menu(look, "Copy", Some("Ctrl+C".into()), copy);
    Some(
        container(card)
            .padding(iced::Padding::ZERO.top(at.y).left(at.x))
            .into(),
    )
}
