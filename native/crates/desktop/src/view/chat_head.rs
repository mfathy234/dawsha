//! The dialogs the chat asks with.

use crate::app::{App, ComposeMsg, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const PREVIEW_WIDTH: f32 = 640.0;
const PREVIEW_HEIGHT: f32 = 320.0;

/// The clear confirmation, or the preview of what another agent would be handed.
pub(super) fn dialogs(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    if !app.chat_shown() {
        return None;
    }
    if let Some(path) = &app.chat.compose.viewing {
        let handle = app
            .chat
            .attachments
            .iter()
            .find(|attachment| &attachment.path == path)
            .and_then(|attachment| attachment.image.as_ref())?;
        let close = ui::btn(&look, ui::Kind::Default, "Close")
            .on_press(Msg::Compose(ComposeMsg::View(None)));
        let body = column![
            ui::image_full_handle(handle.clone(), PREVIEW_HEIGHT),
            row![Space::new().width(Length::Fill), close]
        ]
        .spacing(ui::tokens::SP3);
        let card = ui::dialog_card(&look, PREVIEW_WIDTH, body);
        return Some(ui::dialog_layer(&look, card));
    }
    if let Some(session) = app.chat.compose.clearing {
        let pane = app.panes.iter().find(|x| x.snapshot.session == session)?;
        let question = ui::confirm(
            &look,
            ui::Verb::Clear,
            "session",
            &pane.name,
            "will forget what was said so far. This sends /clear.",
            Msg::Compose(ComposeMsg::Clear),
            Msg::Compose(ComposeMsg::CancelClear),
        );
        return Some(ui::dialog_layer(&look, question));
    }
    let (name, text) = app.chat.compose.preview.as_ref()?;
    let mut actions = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
    if app.chat.handover_file.is_some() {
        actions = actions.push(
            ui::btn(&look, ui::Kind::Ghost, "Reveal last handover").on_press(Msg::RevealHandover),
        );
    }
    let actions = actions.push(
        ui::btn(&look, ui::Kind::Default, "Close").on_press(Msg::Compose(ComposeMsg::ClosePreview)),
    );
    let body = column![
        ui::t(&look, Role::DialogTitle, format!("What {name} gets")),
        ui::tc(
            &look,
            Role::Secondary,
            Ink::Text2,
            format!("It is sent with your next message and comes out of {name}'s limit.")
        ),
        ui::scroll_fit(
            &look,
            ui::t(&look, Role::MonoSm, text.as_str()),
            PREVIEW_HEIGHT
        ),
        actions,
    ]
    .spacing(ui::tokens::SP3);
    let card = ui::dialog_card(&look, PREVIEW_WIDTH, body);
    Some(ui::dialog_layer(&look, card))
}
