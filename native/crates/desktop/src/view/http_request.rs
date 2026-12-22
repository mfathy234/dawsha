//! Renders request tabs and the three compact request header rows.

use crate::app::http::{HttpLayout, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, Space};
use iced::{Element, Length};
use serde_json::Value;

/// Builds the open request tabs, path and URL controls.
pub(super) fn request_area(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    let mut tabs = Vec::new();
    for id in &state.open_requests {
        let Some(request) = request_by_id(state, id) else {
            continue;
        };
        let name = text(request, "name").unwrap_or("Request").to_owned();
        let method = text(request, "method").unwrap_or("GET").to_owned();
        tabs.push(ui::tab(
            format!("{method}  {name}"),
            state.request_id.as_deref() == Some(id),
            Msg::Http(HttpMsg::ActivateRequest(id.clone())),
        ));
    }
    let draft_tab: Element<'static, Msg> = if state.request_is_new {
        ui::chip(
            look,
            ui::Tone::Needs,
            format!("{}  {}", state.request_method, state.request_name),
        )
        .into()
    } else {
        ui::empty_line(look, "")
    };
    let tab_strip = row![
        ui::tabs(look, true, tabs),
        draft_tab,
        ui::icon_btn(
            look,
            ui::icons::PLUS,
            "New request",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::AddRequest)),
        ),
        Space::new().width(Length::Fill),
        environment_controls(state, look),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center)
    .wrap();

    let header = row![
        ui::tc(look, Role::Secondary, Ink::Text2, collection_path(state)),
        ui::field(look, "Request name", state.request_name.clone())
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::SetRequestName(value))),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Default, "Save")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::Save)),
        layout_button(look, "Side", HttpLayout::Side, state.layout, false),
        layout_button(look, "Stack", HttpLayout::Stack, state.layout, false),
        layout_button(
            look,
            "Code snippet",
            HttpLayout::Code,
            state.layout,
            state.code_open
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center)
    .wrap();

    let method_label = match request_kind(state) {
        "websocket" => "WebSocket",
        "graphql" => "GraphQL",
        _ => state.request_method.as_str(),
    };
    let method = ui::btn(look, Kind::Default, format!("{method_label}  ▾"))
        .size(Size::Sm)
        .on_press(Msg::Http(HttpMsg::ToggleMethodMenu));
    let send = if request_kind(state) == "websocket" {
        ui::btn(look, Kind::Primary, "Connect").on_press(Msg::Http(HttpMsg::ConnectWebSocket))
    } else if state.sending {
        ui::btn(look, Kind::Default, "Cancel").on_press(Msg::Http(HttpMsg::CancelSend))
    } else {
        ui::btn(look, Kind::Primary, "Send")
            .icon(ui::icons::PLAY)
            .on_press(Msg::Http(HttpMsg::Send))
    };
    let url_row = row![
        method,
        ui::field(
            look,
            if request_kind(state) == "websocket" {
                "wss://"
            } else {
                "Enter a URL, or paste a cURL command"
            },
            state.request_url.clone()
        )
        .mono()
        .compact()
        .on_input(|value| Msg::Http(HttpMsg::SetRequestUrl(value))),
        send,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .wrap();

    let mut content = column![tab_strip, header, url_row]
        .spacing(ui::tokens::SP2)
        .width(Length::Fill);
    if state.method_menu_open {
        content = content.push(method_menu(look));
    }
    if state.quick_look_open {
        content = content.push(environment_quick_look(state, look));
    }
    content.into()
}

fn layout_button(
    look: &Look,
    label: &'static str,
    layout: HttpLayout,
    selected: HttpLayout,
    code_open: bool,
) -> Element<'static, Msg> {
    ui::icon_btn(
        look,
        match layout {
            HttpLayout::Side => ui::icons::PANEL_RIGHT,
            HttpLayout::Stack => ui::icons::TAB_STACK,
            HttpLayout::Code => ui::icons::CODE,
        },
        label,
        ui::IconSize::Sm,
        if layout == HttpLayout::Code {
            code_open
        } else {
            selected == layout
        },
        Some(Msg::Http(HttpMsg::SetLayout(layout))),
    )
}

fn environment_controls(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    let active = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("environments"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|environment| {
            environment.get("id").and_then(Value::as_str)
                == state
                    .workspace
                    .as_ref()
                    .and_then(|workspace| workspace.get("activeEnvironmentId"))
                    .and_then(Value::as_str)
        })
        .and_then(|environment| environment.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("No environment");
    row![
        ui::btn(look, Kind::Default, active.to_owned())
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::Navigate(
                crate::app::http::HttpPage::Environments
            ))),
        ui::icon_btn(
            look,
            ui::icons::EYE,
            "Environment quick look",
            ui::IconSize::Sm,
            state.quick_look_open,
            Some(Msg::Http(HttpMsg::ToggleQuickLook)),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn environment_quick_look(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    let mut rows = column![ui::tc(look, Role::SectionTitle, Ink::Text, "Environment")]
        .spacing(ui::tokens::SP1);
    if let Some(variables) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("environments"))
        .and_then(Value::as_array)
    {
        for variable in variables {
            let key = text(variable, "name").unwrap_or("");
            let value = variable
                .get("localValue")
                .or_else(|| variable.get("value"))
                .and_then(Value::as_str)
                .unwrap_or("");
            rows = rows.push(ui::list_row(look, format!("{key}  {value}")));
        }
    }
    ui::card(look, rows).into()
}

fn method_menu(look: &Look) -> Element<'static, Msg> {
    let mut items = Vec::new();
    for method in ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"] {
        items.push(
            ui::btn(look, Kind::Default, method)
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::SetRequestMethod(method.to_owned())))
                .into(),
        );
    }
    items.push(
        ui::btn(look, Kind::Default, "WebSocket")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::SetRequestMethod("WS".to_owned())))
            .into(),
    );
    ui::menu(look, 420.0, items)
}

fn request_kind(state: &HttpState) -> &str {
    state.request_kind.as_str()
}

fn collection_path(state: &HttpState) -> String {
    state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|collection| {
            collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
        })
        .and_then(|collection| collection.get("name"))
        .and_then(Value::as_str)
        .map_or_else(|| "Not saved yet".to_owned(), |name| name.to_owned())
}

fn request_by_id<'a>(state: &'a HttpState, id: &str) -> Option<&'a Value> {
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
        .get(id)
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}
