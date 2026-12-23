//! The headers and body editor of the Side panel's quick request.

use super::send;
use crate::app::http::quick::QuickMsg;
use crate::app::{App, Msg};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, Space};
use iced::{Alignment, Element, Length};

/// The headers and body editor under the quick request line.
pub(super) fn detail<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.http.quick;
    let toggle = row![
        ui::btn(
            look,
            Kind::Ghost,
            if state.expanded {
                "Hide headers and body"
            } else {
                "Add headers or body"
            }
        )
        .size(Size::Sm)
        .on_press(send(QuickMsg::Detail)),
        Space::new().width(Length::Fill),
    ];
    if !state.detail_shown() {
        return toggle.into();
    }
    let mut list = column![].spacing(ui::tokens::SP2);
    if !state.filled() {
        list = list.push(toggle);
    }
    for (at, (name, value)) in state.headers.iter().enumerate() {
        list = list.push(
            row![
                ui::field(look, "Header", name.clone())
                    .mono()
                    .compact()
                    .on_input(move |text| send(QuickMsg::HeaderName(at, text))),
                ui::field(look, "Value", value.clone())
                    .mono()
                    .compact()
                    .on_input(move |text| send(QuickMsg::HeaderValue(at, text))),
                ui::icon_btn(
                    look,
                    icons::CLOSE_SMALL,
                    "Remove header",
                    ui::IconSize::Sm,
                    false,
                    Some(send(QuickMsg::RemoveHeader(at))),
                ),
            ]
            .spacing(ui::tokens::SP1)
            .align_y(Alignment::Center),
        );
    }
    list = list.push(row![
        ui::btn(look, Kind::Ghost, "Add header")
            .size(Size::Sm)
            .on_press(send(QuickMsg::AddHeader)),
        Space::new().width(Length::Fill),
    ]);
    match &state.kept_body {
        Some(kind) => list.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            format!("This body is a {kind} body and stays as it was."),
        )),
        None => list.push(
            ui::tile(
                look,
                ui::Tile::Well,
                ui::http_field::area(
                    look,
                    "Body",
                    &state.body,
                    |action| send(QuickMsg::Body(action)),
                    Length::Fixed(88.0),
                ),
            )
            .width(Length::Fill),
        ),
    }
    .into()
}
