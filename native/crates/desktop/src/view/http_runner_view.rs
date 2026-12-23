//! Draws mock server calls.

use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Kind, Look, Role};
use iced::widget::{column, container, row};
use iced::{Element, Length};
use serde_json::Value;

use super::http_response::status_hue;

/// A page's title line: its name, what it is about and its one action.
fn page_head(
    look: &Look,
    title: &'static str,
    note: String,
    action: Option<Element<'static, Msg>>,
) -> Element<'static, Msg> {
    let line = row![
        ui::line(look, Role::SectionTitle, Ink::Text, title),
        http_kit::elided(look, Role::Secondary, Ink::Text3, None, note),
    ]
    .push(action)
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    column![
        container(line).padding([ui::tokens::SP3, ui::tokens::SP4]),
        ui::card::seam(look),
    ]
    .into()
}

/// Draws the active mock server and recent calls.
pub(super) fn mock_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let can_start = state.workspace.as_ref().is_some_and(|workspace| {
        workspace
            .get("collections")
            .and_then(Value::as_array)
            .is_some_and(|collections| {
                collections.iter().any(|collection| {
                    collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
                })
            })
    });
    let control: Option<Element<'static, Msg>> = if state.mock_server.is_some() {
        Some(
            ui::btn(look, Kind::Default, "Stop mock server")
                .on_press(Msg::Http(HttpMsg::StopMock))
                .into(),
        )
    } else if can_start {
        Some(
            ui::btn(look, Kind::Primary, "Start mock server")
                .on_press(Msg::Http(HttpMsg::StartMock))
                .into(),
        )
    } else {
        None
    };
    let note = state.mock_server.as_ref().map_or_else(
        || "serves saved examples on a local port".to_owned(),
        |server| format!("http://127.0.0.1:{}", server.port),
    );
    let hits = state
        .mock_server
        .as_ref()
        .and_then(|server| {
            state
                .mock_manager
                .as_ref()
                .map(|manager| manager.log(&server.id))
        })
        .unwrap_or_default();
    let cells = |time: &'static str| ui::line(look, Role::Caption, Ink::Text3, time);
    let mut rows = column![http_kit::ruled(
        look,
        row![
            container(cells("Method")).width(Length::Fixed(64.0)),
            container(cells("Path")).width(Length::FillPortion(3)),
            container(cells("Status")).width(Length::Fixed(56.0)),
            container(cells("Served")).width(Length::FillPortion(2)),
        ]
        .spacing(ui::tokens::SP2)
        .height(Length::Fixed(24.0))
        .align_y(iced::Alignment::Center),
    )];
    if hits.is_empty() {
        rows = rows.push(
            container(ui::empty_line(
                look,
                if state.mock_server.is_some() {
                    "Waiting for the first call."
                } else if can_start {
                    "Start the server to see calls."
                } else {
                    "Select a collection to start its mock server."
                },
            ))
            .padding([ui::tokens::SP2, 0.0]),
        );
    }
    for hit in hits.into_iter().take(100) {
        let status = u64::from(hit.status);
        rows = rows.push(http_kit::ruled(
            look,
            row![
                container(http_kit::method_word(look, &hit.method)).width(Length::Fixed(64.0)),
                container(http_kit::elided(
                    look,
                    Role::MonoSm,
                    Ink::Text,
                    None,
                    hit.path
                ))
                .width(Length::FillPortion(3)),
                container(http_kit::hued(look, status_hue(status), status.to_string()))
                    .width(Length::Fixed(56.0)),
                container(http_kit::elided(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    None,
                    hit.example_name
                        .unwrap_or_else(|| "no example matches".to_owned()),
                ))
                .width(Length::FillPortion(2)),
            ]
            .spacing(ui::tokens::SP2)
            .height(Length::Fixed(28.0))
            .align_y(iced::Alignment::Center),
        ));
    }
    column![
        page_head(look, "Mock servers", note, control),
        ui::scroll_sized(
            look,
            container(rows).padding(ui::tokens::SP4),
            Length::Fill,
            Length::Fill,
        ),
    ]
    .height(Length::Fill)
    .into()
}
