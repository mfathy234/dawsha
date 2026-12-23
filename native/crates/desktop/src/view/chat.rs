//! The Chat view: the active agent's thread between its head line and the message box.

use super::chat_thread;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, chat_rows, Kind, Look};
use iced::widget::{column, container, responsive, Row, Space};
use iced::{Element, Length, Size};

const LARGE_WIDTH: f32 = 900.0;
const LARGE_HEIGHT: f32 = 560.0;

/// The whole Chat view, in place of the pane grid.
pub(super) fn chat_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let head = super::chat_head::bar(app, &look);
    let mut body = column![chat_rows::column_beside_bar(head)].spacing(ui::tokens::SP3);
    if let Some(error) = &app.chat.error {
        let error = ui::callout(&look, ui::Severity::Error, error.clone(), None);
        body = body.push(chat_rows::column_beside_bar(error));
    }
    if let Some(plan) = super::chat_dock::plan(app, &look) {
        body = body.push(chat_rows::column_beside_bar(plan));
    }
    body = body
        .push(chat_thread::thread(app, &look))
        .push(chat_rows::column_beside_bar(super::chat_dock::cards(
            app, &look,
        )))
        .push(chat_rows::column_beside_bar(super::chat_strip::strip(
            app, &look,
        )))
        .push(chat_rows::column_beside_bar(super::chat_box::area(
            app, &look,
        )));
    container(body)
        .padding([ui::tokens::SP5, 0.0])
        .height(Length::Fill)
        .into()
}

/// The large picture over the whole window, while one is open.
pub(super) fn lightbox(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if app.layout != crate::app::Layout::Chat {
        return None;
    }
    let lightbox = app.chat.lightbox?;
    let handle =
        app.chat
            .image_handle(lightbox.session, lightbox.turn_index, lightbox.image_index)?;
    let image_count = app
        .chat
        .stretches
        .iter()
        .find(|stretch| stretch.session == lightbox.session)
        .and_then(|stretch| stretch.turns.get(lightbox.turn_index))
        .map_or(0, |turn| turn.image_data.len());
    let look = Look::new(p);
    Some(
        responsive(move |size| {
            ui::modal(
                &look,
                Space::new().width(Length::Fill).height(Length::Fill),
                large_picture(&look, lightbox, handle.clone(), image_count, size),
                Msg::ChatLightboxClose,
            )
        })
        .into(),
    )
}

fn large_picture<'a>(
    look: &Look,
    lightbox: crate::chat::ChatLightbox,
    handle: iced::widget::image::Handle,
    image_count: usize,
    window: Size,
) -> Element<'a, Msg> {
    let action = |label: &'static str, action| {
        ui::btn(look, Kind::Ghost, label).on_press(Msg::ChatImageAction(
            lightbox.session,
            lightbox.turn_index,
            lightbox.image_index,
            action,
        ))
    };
    let mut actions = Row::new().spacing(ui::tokens::SP2);
    if image_count > 1 {
        actions = actions
            .push(ui::btn(look, Kind::Ghost, "Previous").on_press(Msg::ChatLightboxStep(-1)))
            .push(ui::btn(look, Kind::Ghost, "Next").on_press(Msg::ChatLightboxStep(1)));
    }
    actions = actions
        .push(action("Copy image", crate::chat::ChatImageAction::Copy))
        .push(action(
            "Open externally",
            crate::chat::ChatImageAction::Open,
        ))
        .push(action(
            "Reveal in folder",
            crate::chat::ChatImageAction::Reveal,
        ))
        .push(ui::btn(look, Kind::Primary, "Close").on_press(Msg::ChatLightboxClose));
    let width = (window.width - ui::tokens::SP8 * 2.0).min(LARGE_WIDTH);
    let height = (window.height - ui::tokens::SP8 * 4.0).min(LARGE_HEIGHT);
    ui::dialog_card(
        look,
        width,
        column![ui::image_full_handle(handle, height), actions.wrap()].spacing(ui::tokens::SP3),
    )
}
