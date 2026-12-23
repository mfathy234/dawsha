//! Customizing Home: the bar with the cards that can be added back, and each card's handle and remove button.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::theme::Palette;
use crate::ui::{self, dash, icons, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Row};
use iced::{Element, Length};

fn send(message: HomeBoardMsg) -> Msg {
    Msg::HomeBoard(message)
}

/// The handle a card is dragged by.
pub(super) fn handle(id: &'static str, p: Palette) -> Element<'static, Msg> {
    dash::drag_handle(
        &Look::new(p),
        send(HomeBoardMsg::Drag(id)),
        send(HomeBoardMsg::Drop),
    )
}

/// The button that takes a card off Home.
pub(super) fn remove_tool(
    id: &'static str,
    title: &'static str,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    ui::tip_on(
        &look,
        ui::btn(&look, Kind::Ghost, "Remove")
            .size(ui::Size::Sm)
            .on_press(send(HomeBoardMsg::Remove(id))),
        format!("Remove {title}"),
    )
}

/// Reset, Done and the cards that are not on Home.
pub(super) fn edit_bar(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let head = row![
        container(ui::tc(
            &look,
            Role::Secondary,
            Ink::Text3,
            "Drag a card by its handle to move it and drag its corner to resize.",
        ))
        .width(Length::Fill),
        ui::segmented(
            &look,
            ui::SegStyle::Quiet,
            true,
            [("Comfortable", false), ("Compact", true)]
                .into_iter()
                .map(|(label, compact)| {
                    let on = app.settings.home_layout.compact == compact;
                    ui::segment(label, on, send(HomeBoardMsg::Compact(compact)))
                })
                .collect(),
        ),
        ui::btn(&look, Kind::Ghost, "Reset")
            .icon(icons::REFRESH)
            .size(ui::Size::Sm)
            .on_press(send(HomeBoardMsg::Reset)),
        ui::btn(&look, Kind::Primary, "Done")
            .icon(icons::CHECK)
            .size(ui::Size::Sm)
            .on_press(send(HomeBoardMsg::Customize(false))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let hidden = app.settings.home_layout.hidden();
    let gallery: Element<'static, Msg> = if hidden.is_empty() {
        ui::tc(&look, Role::Secondary, Ink::Text3, "Every card is on Home.").into()
    } else {
        hidden
            .into_iter()
            .fold(Row::new().spacing(ui::tokens::SP2), |list, info| {
                list.push(ui::tip_on(
                    &look,
                    ui::btn(&look, Kind::Default, info.title)
                        .icon(icons::PLUS)
                        .size(ui::Size::Sm)
                        .on_press(send(HomeBoardMsg::Add(info.id))),
                    info.description,
                ))
            })
            .wrap()
            .into()
    };
    container(column![head, gallery].spacing(ui::tokens::SP3))
        .width(Length::Fill)
        .into()
}
