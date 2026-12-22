//! HTTP panels for WebSocket, cookies, environments, responses, runner and mocks.

use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle, Size};
use iced::widget::{column, row, Space};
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

/// Draws request logs in the bottom console drawer.
pub(super) fn console_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let mut lines = column![].spacing(ui::tokens::SP1);
    if let Some(error) = &state.error {
        lines = lines.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    if let Some(response) = &state.response {
        if let Some(logs) = response.get("logs").and_then(Value::as_array) {
            for entry in logs {
                let text = entry
                    .as_str()
                    .map_or_else(|| entry.to_string(), str::to_owned);
                lines = lines.push(ui::list_row(look, text));
            }
        }
    }
    if lines_is_empty(state) {
        lines = lines.push(ui::empty_line(look, "Nothing yet. Send a request."));
    }
    let head = row![
        ui::tc(look, Role::SectionTitle, Ink::Text, "Console"),
        Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Close console",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::ToggleConsole)),
        ),
    ]
    .align_y(iced::Alignment::Center);
    ui::section(look, "", None, column![head, ui::scroll(look, lines)])
}

/// Draws the shortcut reference opened from the HTTP bottom bar.
pub(super) fn shortcuts_panel(look: &Look) -> Element<'static, Msg> {
    let shortcuts = [
        ("Send request", "Ctrl+Enter"),
        ("Save request", "Ctrl+S"),
        ("New request", "Ctrl+T"),
        ("Close request", "Ctrl+W"),
        ("Switch environment", "Ctrl+E"),
        ("Cancel request", "Esc"),
        ("Console", "Ctrl+Alt+C"),
        ("Code snippet", "Ctrl+Alt+K"),
    ];
    let mut lines = column![].spacing(ui::tokens::SP1);
    for (name, key) in shortcuts {
        lines = lines.push(row![
            ui::tc(look, Role::Body, Ink::Text, name),
            Space::new().width(Length::Fill),
            ui::tc(look, Role::MonoSm, Ink::Text2, key),
        ]);
    }
    ui::card(look, lines).into()
}

/// Draws the request code snippet drawer.
pub(super) fn code_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let languages = [
        ("curl", "cURL"),
        ("fetch", "JavaScript"),
        ("csharp", "C#"),
        ("python", "Python"),
        ("http", "Raw HTTP"),
    ];
    let segments = languages
        .into_iter()
        .map(|(id, label)| {
            ui::segment(
                label,
                state.code_language == id || (state.code_language.is_empty() && id == "curl"),
                Msg::Http(HttpMsg::SetCodeLanguage(id.to_owned())),
            )
        })
        .collect();
    let method = if state.request_kind == "websocket" {
        "GET"
    } else {
        state.request_method.as_str()
    };
    let url = &state.request_url;
    let code = match state.code_language.as_str() {
        "fetch" => format!("fetch({url:?}, {{\n  method: {method:?}\n}});"),
        "csharp" => {
            format!("using var request = new HttpRequestMessage(HttpMethod.{method}, {url:?});")
        }
        "python" => format!("import requests\n\nresponse = requests.request({method:?}, {url:?})"),
        "http" => format!("{method} {url} HTTP/1.1"),
        _ => format!("curl --request {method} --url {}", shell_quote(url)),
    };
    let head = row![
        ui::tc(look, Role::SectionTitle, Ink::Text, "Code snippet"),
        Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Close code snippet",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::ToggleCode)),
        ),
    ]
    .align_y(iced::Alignment::Center);
    column![
        head,
        ui::segmented(look, SegStyle::Quiet, true, segments),
        ui::scroll(look, ui::tc(look, Role::MonoSm, Ink::Text2, code)),
    ]
    .spacing(ui::tokens::SP2)
    .padding(ui::tokens::SP3)
    .width(Length::Fixed(380.0))
    .height(Length::Fill)
    .into()
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn lines_is_empty(state: &crate::app::http::HttpState) -> bool {
    state.error.is_none()
        && state
            .response
            .as_ref()
            .and_then(|response| response.get("logs"))
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
}

/// Returns the active request from the loaded workspace.
pub(super) fn selected_request(state: &crate::app::http::HttpState) -> Option<&Value> {
    state
        .workspace
        .as_ref()?
        .get("collections")?
        .as_array()?
        .iter()
        .find(|collection| {
            collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
        })?
        .get("requests")?
        .get(state.request_id.as_deref()?)
}
