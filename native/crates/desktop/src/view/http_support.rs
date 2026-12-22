//! The WebSocket panel, the cookie jar and the small actions of the HTTP workspace.

use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row};
use iced::{Element, Length};
use serde_json::Value;

/// Draws the WebSocket connection composer and message log.
pub(super) fn websocket_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let connected = state.ws_session.is_some();
    let control = if connected {
        ui::btn(look, Kind::Default, "Disconnect").on_press(Msg::Http(HttpMsg::DisconnectWebSocket))
    } else {
        ui::btn(look, Kind::Primary, "Connect").on_press(Msg::Http(HttpMsg::ConnectWebSocket))
    };
    let composer = column![
        row![
            ui::chip(
                look,
                if connected {
                    ui::Tone::Done
                } else {
                    ui::Tone::Muted
                },
                if connected {
                    "Connected"
                } else {
                    "Disconnected"
                }
            ),
            control
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        row![
            ui::field(look, "Message to send", state.ws_message.clone())
                .label("Message")
                .mono()
                .on_input(|value| Msg::Http(HttpMsg::WebSocketMessage(value))),
            if connected {
                ui::btn(look, Kind::Primary, "Send")
                    .on_press(Msg::Http(HttpMsg::SendWebSocketMessage))
            } else {
                ui::btn(look, Kind::Default, "Send")
            }
        ]
        .spacing(ui::tokens::SP2)
        .wrap()
    ]
    .spacing(ui::tokens::SP2);
    let mut log = column![].spacing(ui::tokens::SP2);
    if state.ws_log.is_empty() {
        log = log.push(ui::empty_line(look, "Connect to see WebSocket messages."));
    } else {
        for event in &state.ws_log {
            let kind = event.get("kind").and_then(Value::as_str).unwrap_or("event");
            let arrow = match kind {
                "message-out" => "↑",
                "message-in" => "↓",
                _ => "•",
            };
            let time = event.get("at").and_then(Value::as_u64).unwrap_or_default();
            let text = event.get("text").and_then(Value::as_str).unwrap_or("");
            log = log.push(ui::list_row(look, format!("{arrow}  {time}  {text}")));
        }
    }
    row![
        ui::card(look, ui::section(look, "Connection", None, composer),)
            .width(Length::FillPortion(1)),
        ui::card::seam_v(look),
        ui::card(look, ui::section(look, "Messages", None, log)).width(Length::FillPortion(1)),
    ]
    .spacing(ui::tokens::SP3)
    .height(Length::Fill)
    .into()
}

/// Draws the workspace cookie jar and its delete actions.
pub(super) fn cookie_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let mut rows = column![row![
        ui::tc(look, Role::SectionTitle, Ink::Text, "Cookies"),
        ui::btn(look, Kind::DangerQuiet, "Clear cookies…")
            .on_press(Msg::Http(HttpMsg::AskClearCookies))
    ]
    .spacing(ui::tokens::SP2)
    .wrap()]
    .spacing(ui::tokens::SP2);
    if state.cookies.is_empty() {
        rows = rows.push(ui::empty_line(look, "No saved cookies."));
    } else {
        let mut domains = std::collections::BTreeMap::<String, Vec<Value>>::new();
        for cookie in &state.cookies {
            let domain = cookie
                .get("domain")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .trim_start_matches('.')
                .to_owned();
            domains.entry(domain).or_default().push(cookie.clone());
        }
        for (domain, cookies) in domains {
            rows = rows.push(ui::group_header(look, domain.clone(), vec![]));
            for cookie in cookies {
                let name = cookie
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Cookie")
                    .to_owned();
                let path = cookie
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("/")
                    .to_owned();
                let original_domain = cookie
                    .get("domain")
                    .and_then(Value::as_str)
                    .unwrap_or(&domain)
                    .to_owned();
                rows = rows.push(
                    row![
                        ui::tc(look, Role::Body, Ink::Text, format!("{name}  {path}")),
                        ui::btn(look, Kind::Default, "Delete")
                            .size(Size::Sm)
                            .on_press(Msg::Http(HttpMsg::DeleteCookie(
                                name,
                                original_domain,
                                path
                            )))
                    ]
                    .spacing(ui::tokens::SP2)
                    .wrap(),
                );
            }
        }
    }
    ui::section(look, "Cookie jar", None, rows)
}

/// Builds a compact HTTP action button.
pub(super) fn action(label: &str, message: HttpMsg, look: &Look) -> Element<'static, Msg> {
    ui::btn(look, Kind::Default, label.to_owned())
        .size(Size::Sm)
        .on_press(Msg::Http(message))
        .into()
}

/// What a variable may show: the current value or the shared one, and dots for a secret.
pub(super) fn variable_value(variable: &Value, field: &str) -> String {
    if variable["type"].as_str() == Some("secret") || variable["secret"].as_bool() == Some(true) {
        return "••••••••".to_owned();
    }
    variable[field].as_str().unwrap_or("").to_owned()
}
