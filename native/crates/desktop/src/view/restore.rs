//! What a restart shows when it could not bring a pane back as it was.

use crate::app::{Msg, RestoreMsg};
use crate::theme::Palette;
use crate::ui::tokens::{SP2, SP3, SP6};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, row};
use iced::{Element, Length};

/// The body of a pane whose folder is gone, as Dawsha 1 words it.
pub(super) fn missing_folder<'a>(
    session: SessionId,
    index: usize,
    folder: &'a str,
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let actions = row![
        ui::btn(&look, Kind::Primary, "Choose folder")
            .on_press(Msg::Restore(RestoreMsg::Choose(session.0))),
        ui::btn(&look, Kind::Ghost, "Close").on_press(Msg::AskClose(index)),
    ]
    .spacing(SP2);
    container(
        column![
            ui::t(&look, Role::CardTitle, "Folder not found"),
            ui::tc(&look, Role::Mono, Ink::Text, folder),
            ui::t(
                &look,
                Role::Body,
                "Choose its new location to resume this session, or close the pane."
            ),
            actions,
        ]
        .spacing(SP3),
    )
    .padding(SP6)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(iced::alignment::Vertical::Center)
    .clip(true)
    .into()
}

pub(super) fn skipped_notice<'a>(p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let restore = ui::btn(&look, Kind::Ghost, "Restore")
        .size(ui::Size::Sm)
        .on_press(Msg::Restore(RestoreMsg::RestoreSkipped));
    ui::toast(
        &look,
        ui::Severity::Warning,
        "Your panes were not restored: the last two starts did not get through restoring them.",
        vec![restore.into()],
        Msg::Restore(RestoreMsg::DismissSkipped),
    )
}
