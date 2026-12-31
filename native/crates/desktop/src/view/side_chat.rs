//! The side chat: a quick question to a copy of a session's conversation, beside the session in its pane.

use crate::app::chat_view::ChatViewMsg;
use crate::app::sessions::SessionsMsg;
use crate::app::side_chat::{composer_id, thread_id, Side, SideAnswer, SideChatMsg, SideTurn, GAP};
use crate::app::{App, Msg};
use crate::ui::chat_text::{self, Ctx, Marks, REPLY};
use crate::ui::{self, chat_rows, icons, IconSize, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::keyboard::{key::Named, Key};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length, Vector};

const ABOUT: &str =
    "A copy of this conversation. It reads files and changes nothing. It uses your limits.";
/// The most the question field grows.
const FIELD: f32 = 132.0;

fn send(message: SideChatMsg) -> Msg {
    Msg::SideChat(message)
}

/// `body` with the side chat of its session beside it, or in its place in a narrow pane.
pub(super) fn beside<'a>(
    app: &'a App,
    session: SessionId,
    size: iced::Size,
    look: &Look,
    body: impl FnOnce() -> Element<'a, Msg>,
) -> Element<'a, Msg> {
    let Some(side) = app.side_chats.open.get(&session) else {
        return body();
    };
    let Some(width) = app.side_chats.beside(session, size.width) else {
        return panel(look, session, side, size.width, true);
    };
    let gap = ui::gutter::grip(
        look,
        Vector::new(GAP, size.height),
        send(SideChatMsg::DragStart),
        |moved| send(SideChatMsg::Drag(moved)),
        send(SideChatMsg::DragEnd),
        send(SideChatMsg::DragReset),
    );
    row![
        container(body()).width(Length::Fill).clip(true),
        gap,
        container(panel(look, session, side, width, false)).width(Length::Fixed(width)),
    ]
    .into()
}

fn panel<'a>(
    look: &Look,
    session: SessionId,
    side: &'a Side,
    width: f32,
    fills: bool,
) -> Element<'a, Msg> {
    let inner = width - 2.0 * ui::tokens::SP3;
    let mut turns = Column::new()
        .spacing(ui::tokens::SP4)
        .padding(iced::Padding::ZERO.bottom(ui::tokens::SP2))
        .width(Length::Fill);
    if side.turns.is_empty() {
        turns = turns.push(ui::tc(
            look,
            Role::Body,
            Ink::Text3,
            "Ask something about this session.",
        ));
    }
    for (index, turn) in side.turns.iter().enumerate() {
        turns = turns.push(asked(look, session, index, turn, side.waiting(), inner));
    }
    let list = ui::layout::scroll_named(look, thread_id(session), turns);
    let body = column![head(look, session, fills), list, field(look, session, side),]
        .spacing(ui::tokens::SP3);
    container(body)
        .padding(iced::Padding {
            top: ui::tokens::SP2,
            right: ui::tokens::SP3,
            bottom: ui::tokens::SP2,
            left: ui::tokens::SP3,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn head<'a>(look: &Look, session: SessionId, fills: bool) -> Element<'a, Msg> {
    let close = |icon, tip| {
        ui::icon_btn(
            look,
            icon,
            tip,
            IconSize::Sm,
            false,
            Some(send(SideChatMsg::Close(session))),
        )
    };
    let mut line = row![].spacing(ui::tokens::SP2).align_y(Alignment::Center);
    if fills {
        line = line.push(close(icons::ARROW_LEFT, "Back to the session"));
    }
    line = line
        .push(ui::t(look, Role::CardTitle, "Side chat"))
        .push(Space::new().width(Length::Fill));
    if !fills {
        line = line.push(close(icons::CLOSE_SMALL, "Close the side chat"));
    }
    column![line, ui::tc(look, Role::Caption, Ink::Text3, ABOUT)]
        .spacing(ui::tokens::SP1)
        .into()
}

fn asked<'a>(
    look: &Look,
    session: SessionId,
    index: usize,
    turn: &'a SideTurn,
    waiting: bool,
    room: f32,
) -> Element<'a, Msg> {
    let question = chat_rows::bubble(look, ui::t(look, Role::Body, ui::isolate(&turn.question)));
    let under: Element<'a, Msg> = match &turn.answer {
        None => row![
            ui::spinner::spinner(look),
            ui::line(look, Role::Body, Ink::Text2, "Working"),
            Space::new().width(Length::Fill),
            small(look, "Stop", Some(SideChatMsg::Stop(session))),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .into(),
        Some(Err(reason)) => column![
            ui::tc(look, Role::Body, Ink::Text2, reason.clone()),
            small(
                look,
                "Try again",
                (!waiting).then_some(SideChatMsg::Retry(session, index)),
            ),
        ]
        .spacing(ui::tokens::SP1)
        .into(),
        Some(Ok(answer)) => column![
            reply(look, answer, room),
            row![
                small(
                    look,
                    "Add to the session",
                    Some(SideChatMsg::Add(session, index))
                ),
                small(look, "Copy", Some(SideChatMsg::Copy(session, index))),
            ]
            .spacing(ui::tokens::SP1),
        ]
        .spacing(ui::tokens::SP1)
        .into(),
    };
    column![container(question).align_right(Length::Fill), under]
        .spacing(ui::tokens::SP3)
        .into()
}

fn small<'a>(look: &Look, label: &'static str, press: Option<SideChatMsg>) -> Element<'a, Msg> {
    ui::btn(look, Kind::Ghost, label)
        .size(ui::Size::Sm)
        .on_press_maybe(press.map(send))
        .into()
}

fn reply(look: &Look, answer: &SideAnswer, room: f32) -> Element<'static, Msg> {
    let web = |url| Msg::Sessions(SessionsMsg::OpenLink(url));
    let links = |run: &str| {
        let at = |place: usize| run.char_indices().nth(place).map_or(run.len(), |c| c.0);
        crate::web_links::plain(run)
            .into_iter()
            .map(|link| (at(link.start), at(link.end), web(link.url)))
            .collect()
    };
    let marks = Marks::default();
    let ctx = Ctx {
        look,
        ink: Ink::Text,
        scale: REPLY,
        fill: true,
        room,
        links: &links,
        web: &web,
        local: &|_| None,
        copy: &|text| Msg::ChatView(ChatViewMsg::Copy(text)),
        diagram: &|_, _| None,
        marks: &marks,
        select: None,
    };
    chat_text::blocks(&ctx, &answer.blocks)
}

fn field<'a>(look: &Look, session: SessionId, side: &'a Side) -> Element<'a, Msg> {
    let ready = !side.waiting() && !side.draft.text().trim().is_empty();
    let tools = row![
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Primary, "Send")
            .size(ui::Size::Sm)
            .on_press_maybe(ready.then(|| send(SideChatMsg::Send(session)))),
    ];
    ui::composer(
        look,
        &side.draft,
        composer_id(session),
        "Ask on the side".into(),
        true,
        FIELD,
        move |action| send(SideChatMsg::Edit(session, action)),
        move |press| {
            let enter = matches!(press.key, Key::Named(Named::Enter)) && !press.modifiers.shift();
            enter.then(|| send(SideChatMsg::Send(session)))
        },
        tools.into(),
        false,
    )
}
