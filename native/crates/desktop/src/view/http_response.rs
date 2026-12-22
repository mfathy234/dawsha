//! Draws response status, response sections and the empty response prompt.

use crate::app::http::{HttpMsg, HttpState, ResponseSection};
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row};
use iced::{Element, Length};
use serde_json::Value;

/// Builds the response panel for the active request.
pub(super) fn response_panel(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    if state.sending {
        return row![
            ui::chip(look, ui::Tone::Needs, "Sending…"),
            ui::btn(look, Kind::Default, "Cancel")
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::CancelSend)),
        ]
        .spacing(ui::tokens::SP2)
        .into();
    }
    let Some(response) = &state.response else {
        return ui::empty(
            look,
            "Send the request to see a response",
            "Ctrl+Enter sends the request.",
            vec![
                ui::btn(look, Kind::Primary, "Send")
                    .on_press(Msg::Http(HttpMsg::Send))
                    .into(),
                ui::btn(look, Kind::Default, "Open console")
                    .on_press(Msg::Http(HttpMsg::ToggleConsole))
                    .into(),
            ],
        );
    };
    let status = response
        .get("status")
        .map_or_else(|| "Request failed".to_owned(), |value| value.to_string());
    let time = response
        .get("timing")
        .and_then(|timing| timing.get("totalMs"))
        .and_then(Value::as_f64)
        .map_or_else(String::new, |value| format!("{value:.1} ms"));
    let size = response
        .get("bodyBytes")
        .and_then(Value::as_u64)
        .map_or_else(String::new, format_bytes);
    let tabs = [
        (ResponseSection::Body, "Body"),
        (ResponseSection::Headers, "Headers"),
        (ResponseSection::Tests, "Tests"),
        (ResponseSection::Timing, "Timing"),
        (ResponseSection::Request, "Request as sent"),
    ]
    .into_iter()
    .map(|(section, label)| {
        let label = if section == ResponseSection::Headers {
            let count = response
                .get("headers")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            format!("Headers {count}")
        } else {
            label.to_owned()
        };
        ui::tab(
            label,
            state.response_tab == section,
            Msg::Http(HttpMsg::SetResponseSection(section)),
        )
    })
    .collect();
    let content = match state.response_tab {
        ResponseSection::Body => response_body(response, state.response_raw, look),
        ResponseSection::Headers => value_view(response.get("headers"), look),
        ResponseSection::Tests => value_view(response.get("tests"), look),
        ResponseSection::Timing => value_view(response.get("timing"), look),
        ResponseSection::Request => value_view(response.get("sent"), look),
    };
    let body_toggle: Element<'static, Msg> = if state.response_tab == ResponseSection::Body {
        ui::btn(
            look,
            Kind::Default,
            if state.response_raw { "Raw" } else { "Pretty" },
        )
        .size(Size::Sm)
        .on_press(Msg::Http(HttpMsg::ToggleResponseRaw))
        .into()
    } else {
        ui::empty_line(look, "")
    };
    column![
        row![
            ui::chip(look, ui::Tone::Done, status),
            ui::tc(look, Role::MonoSm, Ink::Text2, time),
            ui::tc(look, Role::MonoSm, Ink::Text2, size),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::tabs(look, false, tabs),
        body_toggle,
        content,
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fill)
    .into()
}

fn response_body(response: &Value, raw: bool, look: &Look) -> Element<'static, Msg> {
    let body = response
        .get("bodyText")
        .and_then(Value::as_str)
        .unwrap_or("");
    let text = if raw {
        body.to_owned()
    } else {
        serde_json::from_str::<Value>(body)
            .and_then(|value| serde_json::to_string_pretty(&value))
            .unwrap_or_else(|_| body.to_owned())
    };
    ui::scroll(look, ui::tc(look, Role::MonoSm, Ink::Text2, text))
}

fn value_view(value: Option<&Value>, look: &Look) -> Element<'static, Msg> {
    let text = value
        .and_then(|value| serde_json::to_string_pretty(value).ok())
        .unwrap_or_else(|| "No data was kept for this section.".to_owned());
    ui::scroll(look, ui::tc(look, Role::MonoSm, Ink::Text2, text))
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{}.{:01} KB", bytes / 1024, (bytes % 1024) * 10 / 1024)
    } else {
        format!(
            "{}.{:01} MB",
            bytes / 1_048_576,
            (bytes % 1_048_576) * 10 / 1_048_576
        )
    }
}
