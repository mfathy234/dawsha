//! The WebSocket panel, the cookie jar and the small actions of the HTTP workspace.

use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row};
use iced::{Element, Length};
use serde_json::Value;

/// Draws the WebSocket connection composer and the log of this request's socket.
pub(super) fn websocket_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    // A socket belongs to the request that opened it.
    let mine = state.ws_owner.is_none() || state.ws_owner == state.request_tab_id;
    let connected = mine && state.ws_session.is_some();
    let connecting = mine && state.ws_connecting;
    let control = if connected {
        ui::btn(look, Kind::Default, "Disconnect").on_press(Msg::Http(HttpMsg::DisconnectWebSocket))
    } else if connecting {
        ui::btn(look, Kind::Primary, "Connecting…")
    } else {
        ui::btn(look, Kind::Primary, "Connect").on_press(Msg::Http(HttpMsg::ConnectWebSocket))
    };
    let status = if connected {
        "Connected"
    } else if connecting {
        "Connecting"
    } else {
        "Disconnected"
    };
    let send = ui::btn(look, Kind::Default, "Send");
    let composer = row![
        control,
        ui::line(look, Role::Secondary, Ink::Text2, status),
        container(
            ui::field(look, "Message to send", state.ws_message.clone())
                .mono()
                .compact()
                .on_input(|value| Msg::Http(HttpMsg::WebSocketMessage(value))),
        )
        .width(Length::Fill),
        if connected {
            send.on_press(Msg::Http(HttpMsg::SendWebSocketMessage))
        } else {
            send
        },
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut log = column![].spacing(ui::tokens::SP_H);
    if !mine || state.ws_log.is_empty() {
        log = log.push(ui::empty_line(look, "Connect to see WebSocket messages."));
    } else {
        for event in &state.ws_log {
            let kind = event.get("kind").and_then(Value::as_str).unwrap_or("event");
            let arrow = match kind {
                "message-out" => "↑",
                "message-in" => "↓",
                _ => "•",
            };
            let time = event["at"]
                .as_i64()
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map_or_else(String::new, |time| {
                    time.with_timezone(&chrono::Local)
                        .format("%H:%M:%S")
                        .to_string()
                });
            let text = event["text"].as_str().unwrap_or("").to_owned();
            log = log.push(
                row![
                    ui::line(look, Role::MonoSm, Ink::Text3, time),
                    ui::line(look, Role::MonoSm, Ink::Text2, arrow),
                    ui::tc(look, Role::MonoSm, Ink::Text, text)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                ]
                .spacing(ui::tokens::SP2),
            );
        }
    }
    column![
        container(composer).padding([ui::tokens::SP1, ui::tokens::SP3]),
        ui::card::seam(look),
        ui::scroll_sized(
            look,
            container(log).padding(ui::tokens::SP3),
            Length::Fill,
            Length::Fill,
        ),
    ]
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

/// What a variable may show: the current value or the shared one, and dots for a secret.
pub(super) fn variable_value(variable: &Value, field: &str) -> String {
    if variable["type"].as_str() == Some("secret") || variable["secret"].as_bool() == Some(true) {
        return "••••••••".to_owned();
    }
    variable[field].as_str().unwrap_or("").to_owned()
}
