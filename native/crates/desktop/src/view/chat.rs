//! The Chat view: the active agent's thread, slash suggestions and the composer.

use crate::app::{composer_id, App, Msg};
use crate::chat::{suggestions, Row, RowKind};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tile, Tone};
use iced::alignment::Alignment;
use iced::widget::{center, column, row, Column};
use iced::{Element, Length};

/// How many slash-command suggestions the list shows.
const SUGGESTION_ROWS: usize = 8;

/// The whole Chat view, in place of the pane grid.
pub(super) fn chat_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![agent_bar(app, &look)].spacing(ui::tokens::SP3);
    if let Some(error) = &app.chat.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    body = body
        .push(thread(app, &look))
        .push(suggestion_list(app, &look))
        .push(composer(app, &look));
    let page = ui::page(&look, body);
    if let Some(lightbox) = app.chat.lightbox {
        if let Some(handle) =
            app.chat
                .image_handle(lightbox.session, lightbox.turn_index, lightbox.image_index)
        {
            let image_count = app
                .chat
                .stretches
                .iter()
                .find(|stretch| stretch.session == lightbox.session)
                .and_then(|stretch| stretch.turns.get(lightbox.turn_index))
                .map_or(0, |turn| turn.image_data.len());
            let mut actions = iced::widget::Row::new().spacing(ui::tokens::SP2);
            if image_count > 1 {
                actions = actions
                    .push(
                        ui::btn(&look, Kind::Ghost, "Previous").on_press(Msg::ChatLightboxStep(-1)),
                    )
                    .push(ui::btn(&look, Kind::Ghost, "Next").on_press(Msg::ChatLightboxStep(1)));
            }
            actions = actions
                .push(
                    ui::btn(&look, Kind::Ghost, "Copy image").on_press(Msg::ChatImageAction(
                        lightbox.session,
                        lightbox.turn_index,
                        lightbox.image_index,
                        crate::chat::ChatImageAction::Copy,
                    )),
                )
                .push(ui::btn(&look, Kind::Ghost, "Open externally").on_press(
                    Msg::ChatImageAction(
                        lightbox.session,
                        lightbox.turn_index,
                        lightbox.image_index,
                        crate::chat::ChatImageAction::Open,
                    ),
                ))
                .push(ui::btn(&look, Kind::Ghost, "Reveal in folder").on_press(
                    Msg::ChatImageAction(
                        lightbox.session,
                        lightbox.turn_index,
                        lightbox.image_index,
                        crate::chat::ChatImageAction::Reveal,
                    ),
                ))
                .push(ui::btn(&look, Kind::Primary, "Close").on_press(Msg::ChatLightboxClose));
            let dialog = ui::dialog_card(
                &look,
                900.0,
                iced::widget::column![ui::image_full_handle(handle), actions.wrap(),]
                    .spacing(ui::tokens::SP3),
            );
            return ui::modal(&look, page, dialog, Msg::ChatLightboxClose);
        }
    }
    page
}

fn agent_bar(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut bar = row![ui::t(look, Role::Secondary, "Chat with")]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    for pane in app.panes.iter().filter(|pane| pane.kind.agent().is_some()) {
        let session = pane.snapshot.session;
        let active = app.chat.active_session() == Some(session);
        let name = pane.name.clone();
        let message = (!active).then_some(Msg::ChatSwitch(session));
        bar = bar.push(
            ui::chip(
                look,
                if active { Tone::Accent } else { Tone::Neutral },
                name,
            )
            .on_press_maybe(message),
        );
    }
    if let Some(todo) = &app.chat.todo {
        bar = bar.push(ui::t(
            look,
            Role::Secondary,
            format!("To-dos {}/{} · {}", todo.done, todo.total, todo.current),
        ));
    }
    if app.chat.handover_file.is_some() {
        bar = bar.push(ui::btn(look, Kind::Ghost, "Reveal handover").on_press(Msg::RevealHandover));
    }
    bar.wrap().into()
}

fn thread<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let rows = app.chat.visible_rows();
    let mut lines = Column::new().spacing(ui::tokens::SP2).width(Length::Fill);
    if rows.is_empty() {
        lines = lines.push(ui::empty_line(look, empty_line(app)));
    }
    for row in &rows {
        lines = lines.push(row_view(row, look));
    }
    ui::scroll_on(look, lines, |viewport| {
        Msg::ChatScrolled(viewport.relative_offset().y)
    })
}

fn empty_line(app: &App) -> &'static str {
    if app.chat.active_session().is_some() {
        "Nothing in this chat yet. Send a message below."
    } else {
        "Start Claude Code, Codex or Antigravity to chat with it."
    }
}

fn row_view(row: &Row, look: &Look) -> Element<'static, Msg> {
    if row.kind == RowKind::Divider {
        return center(ui::t(look, Role::Caption, row.text.clone())).into();
    }
    let (tone, ink) = match row.kind {
        RowKind::User => (Tone::Accent, Ink::Text),
        RowKind::Tool => (Tone::Neutral, Ink::Text2),
        _ => (Tone::Neutral, Ink::Text),
    };
    let speaker = ui::chip(look, tone, row.who.clone());
    let message = ui::tile(
        look,
        Tile::Raised,
        ui::tc(look, Role::Body, ink, row.text.clone()),
    );
    let mut body = column![speaker, message].spacing(ui::tokens::SP1);
    for error in &row.image_errors {
        let label = if error.contains("outside") || error.contains("Network") {
            "Image not shown: it is outside this project"
        } else {
            "Image not available"
        };
        body = body.push(ui::t(look, Role::Caption, label));
    }
    if !row.images.is_empty() {
        let mut images = iced::widget::Row::new()
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        for (image_index, handle) in row.image_indices.iter().zip(&row.images) {
            if let (Some(session), Some(turn_index)) = (row.session, row.turn_index) {
                images = images.push(ui::content_button(
                    look,
                    Kind::Ghost,
                    ui::image_thumbnail_handle(look, handle.clone()),
                    Msg::ChatLightboxOpen(session, turn_index, *image_index),
                ));
            }
        }
        body = body.push(images.wrap());
    }
    body.into()
}

fn suggestion_list(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP1);
    for command in suggestions(&app.chat.draft, &app.chat.commands)
        .into_iter()
        .take(SUGGESTION_ROWS)
    {
        let label = format!("/{} · {}", command.name, command.description);
        list = list.push(
            ui::btn(look, Kind::Ghost, label)
                .fill()
                .on_press(Msg::ChatPick(command.name)),
        );
    }
    list.into()
}

fn composer(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(kind) = app.chat.active_kind() {
        body = body.push(ui::t(
            look,
            Role::Secondary,
            format!("Reply to {}", kind.label()),
        ));
    }
    for attachment in &app.chat.attachments {
        body = body.push(
            row![
                ui::image_thumbnail_handle(look, attachment.image.clone()),
                ui::t(look, Role::Secondary, attachment.path.clone()),
                ui::btn(look, Kind::Ghost, "Remove image")
                    .on_press(Msg::ChatRemoveImage(attachment.path.clone())),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center)
            .wrap(),
        );
    }
    let input = ui::field(look, "Type a message…", app.chat.draft.clone())
        .id(composer_id())
        .on_input(Msg::ChatDraft)
        .on_paste(Msg::ChatPaste)
        .on_submit(Msg::ChatSend);
    let attach = ui::btn(look, Kind::Ghost, "Attach image")
        .on_press_maybe(app.chat.active_session().map(|_| Msg::ChatPickImage));
    let send = ui::btn(look, Kind::Primary, "Send")
        .on_press_maybe(app.chat.active_session().map(|_| Msg::ChatSend));
    body.push(
        row![input, attach, send]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center)
            .wrap(),
    )
    .into()
}
