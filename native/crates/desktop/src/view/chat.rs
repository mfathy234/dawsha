//! The Chat view: the active agent's thread, the agents the chat can move to, slash suggestions and the composer.

use super::widgets::{bold, control};
use crate::app::{composer_id, App, Msg};
use crate::chat::{suggestions, Row, RowKind};
use crate::theme::Palette;
use iced::widget::{button, center, column, container, row, scrollable, text, text_input, Column};
use iced::{Alignment, Element, Length, Padding};

/// How many slash-command suggestions the list shows.
const SUGGESTION_ROWS: usize = 8;

/// The whole Chat view, in place of the pane grid.
pub(super) fn chat_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut body = column![agent_bar(app, p)].spacing(10);
    if let Some(error) = &app.chat.error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    body = body.push(thread(app, p));
    body = body.push(suggestion_list(app, p));
    body = body.push(composer(app, p));
    container(body)
        .padding(Padding::from([8.0, 12.0]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn agent_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut bar = row![text("Chat with").size(12).color(p.text3)]
        .spacing(8)
        .align_y(Alignment::Center);
    for pane in app.panes.iter().filter(|pane| pane.kind.agent().is_some()) {
        let session = pane.snapshot.session;
        let active = app.chat.active_session() == Some(session);
        bar = bar.push(
            button(text(pane.name.clone()).size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, active))
                .on_press_maybe((!active).then_some(Msg::ChatSwitch(session))),
        );
    }
    if let Some(todo) = &app.chat.todo {
        let line = format!("To-dos {}/{} · {}", todo.done, todo.total, todo.current);
        bar = bar.push(text(line).size(12).color(p.text2));
    }
    bar.into()
}

fn thread(app: &App, p: Palette) -> Element<'_, Msg> {
    let rows = app.chat.visible_rows();
    let mut lines = Column::new().spacing(12).width(Length::Fill);
    if rows.is_empty() {
        lines = lines.push(text(empty_line(app)).size(12).color(p.text2));
    }
    for row in &rows {
        lines = lines.push(row_view(row, p));
    }
    scrollable(lines)
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn empty_line(app: &App) -> &'static str {
    if app.chat.active_session().is_some() {
        "Nothing in this chat yet. Send a message below."
    } else {
        "Start Claude Code, Codex or Antigravity to chat with it."
    }
}

fn row_view(row: &Row, p: Palette) -> Element<'static, Msg> {
    if row.kind == RowKind::Divider {
        return center(text(row.text.clone()).size(11).color(p.text3)).into();
    }
    let (who_color, body_color) = match row.kind {
        RowKind::User => (p.accent, p.text),
        RowKind::Tool => (p.text3, p.text2),
        _ => (p.text3, p.text),
    };
    column![
        text(row.who.clone()).size(11).font(bold()).color(who_color),
        text(row.text.clone()).size(13).color(body_color),
    ]
    .spacing(2)
    .into()
}

fn suggestion_list(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut list = Column::new().spacing(4);
    for command in suggestions(&app.chat.draft, &app.chat.commands)
        .into_iter()
        .take(SUGGESTION_ROWS)
    {
        let label = row![
            text(format!("/{}", command.name))
                .size(12)
                .font(bold())
                .color(p.text),
            text(command.description).size(11).color(p.text3),
        ]
        .spacing(8);
        list = list.push(
            button(label)
                .padding(Padding::from([3.0, 8.0]))
                .width(Length::Fill)
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::ChatPick(command.name)),
        );
    }
    list.into()
}

fn composer(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut column_of = Column::new().spacing(6);
    if let Some(kind) = app.chat.active_kind() {
        column_of = column_of.push(
            text(format!("Reply to {}", kind.label()))
                .size(12)
                .color(p.text2),
        );
    }
    let input = text_input("Type a message…", &app.chat.draft)
        .id(composer_id())
        .padding(8)
        .size(13)
        .on_input(Msg::ChatDraft)
        .on_submit(Msg::ChatSend);
    let send = button(text("Send").size(13))
        .padding(Padding::from([6.0, 12.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe(app.chat.active_session().map(|_| Msg::ChatSend));
    column_of
        .push(
            row![input.width(Length::Fill), send]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .into()
}
