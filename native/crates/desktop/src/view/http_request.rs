//! The request's path line and address line.

use crate::app::http::{HttpLayout, HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_field, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

/// Draws `Collection / Folder / name`, the save and layout controls, and the address line.
pub(super) fn request_area<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        let send = Send::fit(state, size.width);
        column![
            crumbs(state, &look, send != Send::Hinted, size.width),
            address_line(state, &look, send)
        ]
        .into()
    })
    .height(Length::Shrink)
    .into()
}

/// The address keeps at least this much, about 24 characters.
const ADDRESS_MIN: f32 = 230.0;

/// What the address line gives up so that the address stays readable.
#[derive(Clone, Copy, PartialEq)]
enum Send {
    Hinted,
    Plain,
    Above,
}

impl Send {
    fn fit(state: &HttpState, width: f32) -> Self {
        let method = ui::text_width(method_label(state), Role::Label, None) + 64.0;
        let room = width - 2.0 * ui::tokens::SP3 - method - 12.0;
        if room - 144.0 >= ADDRESS_MIN {
            Self::Hinted
        } else if room - 72.0 >= ADDRESS_MIN {
            Self::Plain
        } else {
            Self::Above
        }
    }
}

fn method_label(state: &HttpState) -> &str {
    match state.request_kind.as_str() {
        "websocket" => "WebSocket",
        "graphql" => "GraphQL",
        _ => state.request_method.as_str(),
    }
}

fn folders_of<'a>(
    collection: &'a Value,
    order: &Value,
    id: &str,
    depth: usize,
) -> Option<Vec<&'a str>> {
    for child in order.as_array()?.iter().filter_map(Value::as_str) {
        if child == id {
            return Some(Vec::new());
        }
        let Some(folder) = collection["folders"].get(child) else {
            continue;
        };
        if depth > 16 {
            return None;
        }
        if let Some(mut path) = folders_of(
            collection,
            &collection["folders"][child]["order"],
            id,
            depth + 1,
        ) {
            path.insert(0, folder["name"].as_str().unwrap_or("Folder"));
            return Some(path);
        }
    }
    None
}

fn path_of(state: &HttpState) -> String {
    if state.request_is_new {
        return "Not saved yet /".to_owned();
    }
    let Some(collection) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|item| item["id"].as_str() == state.collection_id.as_deref())
    else {
        return String::new();
    };
    let mut parts = vec![collection["name"].as_str().unwrap_or("Collection")];
    if let Some(id) = state.request_id.as_deref() {
        parts.extend(folders_of(collection, &collection["order"], id, 0).unwrap_or_default());
    }
    format!("{} /", parts.join(" / "))
}

fn crumbs<'a>(state: &HttpState, look: &Look, tight: bool, width: f32) -> Element<'a, Msg> {
    let name_width =
        (ui::text_width(&state.request_name, Role::Label, None) + 24.0).clamp(80.0, 320.0);
    let folders = ui::fit_width(&path_of(state), 240.0, Role::Secondary, None);
    // The tab's dot says it too, so the words go when the line has no room for all of them.
    let controls = if tight { 160.0 } else { 196.0 };
    let unsaved = ui::text_width(&folders, Role::Secondary, None)
        + name_width
        + ui::text_width("· unsaved", Role::Secondary, None)
        + controls
        <= width - 36.0;
    let mut path = row![
        ui::line(look, Role::Secondary, Ink::Text3, folders),
        container(http_field::cell(
            look,
            "Request name",
            &state.request_name,
            &[],
            http_field::CellStyle::default(),
            Some(Box::new(|value| Msg::Http(HttpMsg::SetRequestName(value)))),
        ))
        .width(Length::Fixed(name_width)),
    ]
    .spacing(ui::tokens::SP_H)
    .align_y(Vertical::Center);
    if state.request_is_dirty && unsaved {
        path = path.push(ui::line(look, Role::Secondary, Ink::Text3, "· unsaved"));
    }
    let layout = |icon, tip: &'static str, value: HttpLayout, on: bool| {
        ui::icon_btn(
            look,
            icon,
            tip,
            ui::IconSize::Md,
            on,
            Some(Msg::Http(HttpMsg::SetLayout(value))),
        )
    };
    let save = http_buttons::quiet(
        look,
        Some(ui::icons::SAVE),
        "Save",
        (!tight).then_some("Ctrl S"),
        false,
        Msg::Http(HttpMsg::Save),
    );
    let controls = row![
        if tight {
            ui::tip_on(look, save, crate::shortcuts::shown("Save (Ctrl S)"))
        } else {
            save
        },
        layout(
            ui::icons::SPLIT_STACK,
            "Response below",
            HttpLayout::Stack,
            state.layout == HttpLayout::Stack,
        ),
        layout(
            ui::icons::PANEL_RIGHT,
            "Response beside",
            HttpLayout::Side,
            state.layout == HttpLayout::Side,
        ),
        layout(
            ui::icons::CODE,
            "Code snippet (Ctrl+Alt+K)",
            HttpLayout::Code,
            state.code_open,
        ),
    ]
    .spacing(ui::tokens::SP_H)
    .align_y(Vertical::Center);
    container(
        row![
            container(path).width(Length::Fill).clip(true),
            Space::new().width(Length::Fixed(ui::tokens::SP2)),
            controls,
        ]
        .align_y(Vertical::Center),
    )
    .height(Length::Fixed(38.0))
    .padding(Padding {
        top: ui::tokens::SP1,
        right: ui::tokens::SP2,
        bottom: 0.0,
        left: ui::tokens::SP3,
    })
    .align_y(Vertical::Center)
    .into()
}

fn method_menu<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let item = |label: &str, value: &str, on: bool| {
        ui::menu_item(
            look,
            ui::Lead::None,
            label.to_owned(),
            None,
            on,
            Some(Msg::Http(HttpMsg::SetRequestMethod(value.to_owned()))),
        )
    };
    let kind = state.request_kind.as_str();
    let mut items: Vec<Element<'a, Msg>> =
        ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]
            .into_iter()
            .map(|method| {
                item(
                    method,
                    method,
                    kind == "http" && state.request_method == method,
                )
            })
            .collect();
    items.push(ui::menu_separator(look));
    items.push(ui::menu_group(look, "Other request types"));
    items.push(item("GraphQL", "GraphQL", kind == "graphql"));
    items.push(item("WebSocket", "WS", kind == "websocket"));
    items.push(ui::menu_item(
        look,
        ui::Lead::None,
        "gRPC",
        Some("later".to_owned()),
        false,
        None,
    ));
    ui::menu(look, 190.0, items)
}

fn address_line<'a>(state: &'a HttpState, look: &Look, send: Send) -> Element<'a, Msg> {
    let socket = state.request_kind == "websocket";
    let label = method_label(state);
    let method = ui::hung_menu(
        http_buttons::method_button(
            look,
            label,
            Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Method))),
        ),
        (state.menu == Some(HttpMenu::Method)).then(|| method_menu(state, look)),
        Msg::Http(HttpMsg::ToggleMenu(None)),
    );
    let field = http_field::address(
        look,
        if socket {
            "wss://…"
        } else {
            "Enter a URL, or paste a curl"
        },
        &state.request_url,
        &state.known_variables,
        |value| Msg::Http(HttpMsg::SetRequestUrl(value)),
        Msg::Http(HttpMsg::SubmitUrl),
    );
    let address = crate::view::http_code::hoverable(
        state,
        look,
        field,
        "address".to_owned(),
        &state.request_url,
        Role::Mono,
        14.0,
    );
    let pill = |label, key: &'static str, message| {
        let plain = send != Send::Hinted;
        let button = http_buttons::send_button(look, label, if plain { "" } else { key }, message);
        if plain {
            ui::tip_on(
                look,
                button,
                crate::shortcuts::shown(&format!("{label} ({key})")),
            )
        } else {
            button
        }
    };
    let go = if state.sending {
        Some(pill("Cancel", "Esc", Msg::Http(HttpMsg::CancelSend)))
    } else {
        (!socket).then(|| pill("Send", "Ctrl Enter", Msg::Http(HttpMsg::Send)))
    };
    let line: Element<'a, Msg> = if send == Send::Above && go.is_some() {
        let first = row![method, Space::new().width(Length::Fill)]
            .push(go)
            .align_y(Vertical::Center);
        column![first, address].spacing(6).into()
    } else {
        row![method, address]
            .push(go)
            .spacing(6)
            .align_y(Vertical::Center)
            .into()
    };
    container(
        column![line]
            .push(super::http_variables::chips(state, look))
            .spacing(ui::tokens::SP1),
    )
    .padding(Padding {
        top: ui::tokens::SP2,
        right: ui::tokens::SP3,
        bottom: 10.0,
        left: ui::tokens::SP3,
    })
    .into()
}
