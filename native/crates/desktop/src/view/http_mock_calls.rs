//! The table of calls a mock server answered.

use super::{muted, status_hue};
use crate::app::http::mocks::Panel;
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Look, Role};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length};

fn call_row<'a>(look: &Look, cells: [Element<'a, Msg>; 4]) -> Element<'a, Msg> {
    let [time, request, status, served] = cells;
    http_kit::ruled(
        look,
        container(
            row![
                container(time).width(Length::Fixed(72.0)),
                container(request).width(Length::FillPortion(3)).clip(true),
                container(status).width(Length::Fixed(48.0)),
                container(served).width(Length::FillPortion(2)).clip(true),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
        )
        .padding([4.0, 0.0]),
    )
}

pub(super) fn calls<'a>(look: &Look, panel: &'a Panel) -> Element<'a, Msg> {
    let cell = |words: &'static str| ui::line(look, Role::Caption, Ink::Text3, words).into();
    let mut list = column![
        ui::line(look, Role::Label, Ink::Text, "Calls"),
        call_row(
            look,
            [
                cell("Time"),
                cell("Request"),
                cell("Status"),
                cell("Served")
            ]
        ),
    ];
    for hit in panel.hits.iter().take(100) {
        let clock = i64::try_from(hit.at)
            .ok()
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_default();
        let status = u64::from(hit.status);
        list = list.push(call_row(
            look,
            [
                muted(look, clock),
                http_kit::elided(
                    look,
                    Role::MonoSm,
                    Ink::Text,
                    None,
                    format!("{} {}", hit.method, hit.path),
                ),
                http_kit::hued(look, status_hue(status), status.to_string()),
                http_kit::elided(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    None,
                    hit.example_name
                        .clone()
                        .unwrap_or_else(|| "no example matches".to_owned()),
                ),
            ],
        ));
    }
    if panel.hits.is_empty() {
        list = list.push(muted(
            look,
            if panel.live.is_some() {
                "Waiting for the first call."
            } else {
                "Start the server to see calls."
            },
        ));
    }
    list.spacing(2).into()
}
