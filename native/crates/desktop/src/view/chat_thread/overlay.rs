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

/// Whether the chat's project keeps knowledge, so a selection can become a fact.
fn keeps_facts(app: &App) -> bool {
    app.chat
        .active_session()
        .and_then(|session| crate::app::notebook_links::pane_project(app, session))
        .is_some_and(|folder| {
            let key = app.knowledge.key_of(&folder);
            app.settings.knowledge.is_on(&key)
        })
}

/// The right-click menu of the thread's selection, at the pointer.
pub(super) fn copy_menu<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let at = app.chat.view.select.menu?;
    let copy = crate::app::chat_select::msg(SelectMsg::Copy);
    let mut entries = vec![(
        ui::icons::COPY,
        "Copy".to_string(),
        Some("Ctrl+C".into()),
        copy,
    )];
    entries.push((
        ui::icons::SPEECH,
        "Quote".to_string(),
        None,
        crate::app::chat_select::msg(SelectMsg::Quote),
    ));
    if keeps_facts(app) {
        let keep = crate::app::chat_select::msg(SelectMsg::Keep);
        entries.push((ui::icons::READING, "Keep as knowledge".into(), None, keep));
    }
    let card = chat_rows::selection_menu_of(look, entries);
    Some(
        container(card)
            .padding(iced::Padding::ZERO.top(at.y).left(at.x))
            .into(),
    )
}

/// Copy and Quote beside the pointer at the end of a selected passage.
pub(super) fn selection_bar<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let select = &app.chat.view.select;
    let at = select
        .at
        .filter(|_| select.range().is_some() && select.menu.is_none())?;
    let (width, _) = super::super::chat::pane_size(app)?;
    let bar_width = 144.0;
    let left = at.x.min((width - bar_width).max(0.0)).max(0.0);
    let top = at.y + ui::tokens::H_MD;
    let bar = row![
        ui::btn(look, ui::Kind::Ghost, "Quote")
            .size(ui::Size::Sm)
            .on_press(crate::app::chat_select::msg(SelectMsg::Quote)),
        ui::btn(look, ui::Kind::Ghost, "Copy")
            .size(ui::Size::Sm)
            .on_press(crate::app::chat_select::msg(SelectMsg::Copy)),
    ]
    .spacing(ui::tokens::SP1);
    let bar = ui::card(look, bar).padding(ui::tokens::SP1);
    Some(
        container(bar)
            .padding(iced::Padding::ZERO.top(top).left(left))
            .into(),
    )
}
