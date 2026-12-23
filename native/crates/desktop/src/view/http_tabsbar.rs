//! The open request tabs and the environment controls above the request.

use crate::app::http::tree_ops::TreeMsg;
use crate::app::http::{HttpMenu, HttpMsg, HttpPage, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_kit, Ink, Look, Role};
use crate::view::http_support::variable_value;
use iced::alignment::Vertical;
use iced::widget::{column, container, mouse_area, responsive, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

struct OpenTab {
    name: String,
    method: String,
    dirty: bool,
}

fn open_tab(state: &HttpState, id: &str) -> Option<OpenTab> {
    if state.request_tab_id.as_deref() == Some(id) {
        return Some(OpenTab {
            name: state.request_name.clone(),
            method: shown_method(&state.request_kind, &state.request_method),
            dirty: state.request_is_dirty,
        });
    }
    let (request, dirty) = match state.request_tabs.get(id) {
        Some(tab) => (
            serde_json::from_str::<Value>(&tab.editor_text).ok()?,
            tab.dirty,
        ),
        None => (saved_request(state, id)?.clone(), false),
    };
    let field = |key: &str| request.get(key).and_then(Value::as_str);
    Some(OpenTab {
        name: field("name").unwrap_or("Request").to_owned(),
        method: shown_method(
            field("kind").unwrap_or("http"),
            field("method").unwrap_or("GET"),
        ),
        dirty,
    })
}

fn shown_method(kind: &str, method: &str) -> String {
    match kind {
        "websocket" => "WS".to_owned(),
        "graphql" => "GQL".to_owned(),
        _ => method.to_owned(),
    }
}

fn saved_request<'a>(state: &'a HttpState, id: &str) -> Option<&'a Value> {
    state
        .workspace
        .as_ref()?
        .get("collections")?
        .as_array()?
        .iter()
        .find_map(|collection| collection.get("requests")?.get(id))
}

/// The tabs, their names cut shorter as more of them share the line.
fn request_tabs<'a>(state: &HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
    let count = u8::try_from(state.open_requests.len().max(1)).map_or(32.0, f32::from);
    // When they do not fit, only the open tab keeps its full name and close button.
    let tight = width / count < 130.0;
    let budget = if tight {
        ((width - 140.0) / (count - 1.0).max(1.0) - 62.0).clamp(14.0, 80.0)
    } else {
        (width / count - 94.0).clamp(36.0, 130.0)
    };
    let mut tabs = row![].spacing(ui::tokens::SP_H);
    for id in &state.open_requests {
        let Some(tab) = open_tab(state, id) else {
            continue;
        };
        let selected = state.request_tab_id.as_deref() == Some(id.as_str());
        let key = format!("tab:{id}");
        let hovered = state.hovered_key_value.as_deref() == Some(key.as_str());
        let ink = if selected { Ink::Text } else { Ink::Text2 };
        let shown = ui::fit_width(
            &tab.name,
            if tight && selected { 40.0 } else { budget },
            Role::Body,
            None,
        );
        let cut = shown != tab.name;
        let word: Element<'a, Msg> = ui::line(look, Role::Body, ink, shown).into();
        let mut content = row![
            http_kit::method_word(look, &tab.method),
            if cut {
                ui::tip_on(look, word, tab.name.clone())
            } else {
                word
            },
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        if tab.dirty {
            content = content.push(ui::swatch(look.p.text2, 6.0, 6.0, 3.0));
        }
        let close: Element<'a, Msg> = if selected || hovered {
            ui::icon_btn(
                look,
                ui::icons::CLOSE_SMALL,
                "Close tab (Ctrl+W)",
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(HttpMsg::CloseRequest(id.clone()))),
            )
        } else if tight {
            Space::new().into()
        } else {
            Space::new().width(Length::Fixed(ui::tokens::H_SM)).into()
        };
        content = content.push(close);
        let tab = http_kit::request_tab(
            look,
            content,
            selected,
            Msg::Http(HttpMsg::ActivateRequest(id.clone())),
        );
        let tab = ui::hover_area(
            tab,
            Msg::Http(HttpMsg::HoverKeyValue(Some(key))),
            Msg::Http(HttpMsg::HoverKeyValue(None)),
        );
        tabs = tabs
            .push(mouse_area(tab).on_middle_press(Msg::Http(HttpMsg::CloseRequest(id.clone()))));
    }
    http_kit::strip(tabs)
}

/// Draws the tab line with the environment picker at its end.
pub(super) fn tabs_bar<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let look_copy = *look;
    let bar = responsive(move |size| {
        let look = &look_copy;
        let narrow = size.width < 520.0;
        let back = state.return_to.as_ref().map(|back| {
            http_buttons::quiet(
                look,
                Some(ui::icons::CHEVRON_LEFT),
                ui::fit_text(&back.label, if narrow { 8 } else { 18 }),
                None,
                false,
                Msg::Http(HttpMsg::Tree(TreeMsg::Return)),
            )
        });
        row![
            container(responsive(move |size| request_tabs(
                state, &look_copy, size.width
            )))
            .width(Length::Fill),
            ui::icon_btn(
                look,
                ui::icons::PLUS,
                "New request (Ctrl+T)",
                ui::IconSize::Md,
                false,
                Some(Msg::Http(HttpMsg::AddRequest)),
            ),
            environment_picker(state, look, if narrow { 7 } else { 22 }),
            quick_look(state, look),
        ]
        .push(back)
        .spacing(if narrow {
            ui::tokens::SP1
        } else {
            ui::tokens::SP2
        })
        .align_y(Vertical::Center)
        .into()
    });
    column![
        container(bar).height(Length::Fixed(41.0)).padding(Padding {
            top: ui::tokens::SP2,
            right: ui::tokens::SP2,
            bottom: 0.0,
            left: ui::tokens::SP2,
        }),
        ui::card::seam(look),
    ]
    .into()
}

fn environments(state: &HttpState) -> &[Value] {
    state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("environments"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn active_environment(state: &HttpState) -> Option<&Value> {
    let id = state
        .workspace
        .as_ref()?
        .get("activeEnvironmentId")?
        .as_str()?;
    environments(state)
        .iter()
        .find(|environment| environment["id"].as_str() == Some(id))
}

fn variables(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    value
        .and_then(|value| value.get("variables").or(Some(value)))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|variable| variable["enabled"].as_bool() != Some(false))
}

fn shown_value(variable: &Value) -> String {
    let current = variable["currentValue"].as_str().unwrap_or("");
    let field = if current.is_empty() {
        "value"
    } else {
        "currentValue"
    };
    variable_value(variable, field)
}

fn environment_picker<'a>(state: &HttpState, look: &Look, chars: usize) -> Element<'a, Msg> {
    let active = active_environment(state);
    let name = active
        .and_then(|environment| environment["name"].as_str())
        .unwrap_or("No environment")
        .to_owned();
    let popup = (state.menu == Some(HttpMenu::Environment)).then(|| {
        let mut items: Vec<Element<'a, Msg>> = Vec::new();
        for environment in environments(state) {
            let Some(id) = environment["id"].as_str() else {
                continue;
            };
            let hint = variables(Some(environment))
                .find(|variable| variable["key"].as_str() == Some("baseUrl"))
                .map(|variable| ui::fit_text(&shown_value(variable), 26));
            items.push(ui::menu_item(
                look,
                ui::Lead::None,
                environment["name"].as_str().unwrap_or("Environment"),
                hint,
                active.is_some_and(|active| active["id"].as_str() == Some(id)),
                Some(Msg::Http(HttpMsg::SetEnvironment(Some(id.to_owned())))),
            ));
        }
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            "No environment",
            None,
            active.is_none(),
            Some(Msg::Http(HttpMsg::SetEnvironment(None))),
        ));
        items.push(ui::menu_separator(look));
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            "Manage environments…",
            None,
            false,
            Some(Msg::Http(HttpMsg::Navigate(HttpPage::Environments))),
        ));
        ui::menu(look, 320.0, items)
    });
    ui::hung_menu(
        http_buttons::drop_button(
            look,
            Some(ui::icons::ENV),
            ui::fit_text(&name, chars),
            Length::Shrink,
            Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Environment))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    )
}

fn quick_look<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let open = state.menu == Some(HttpMenu::QuickLook);
    let popup = open.then(|| {
        let active = active_environment(state);
        let title = active
            .and_then(|environment| environment["name"].as_str())
            .unwrap_or("No environment");
        let row_of = |variable: &Value| -> Element<'a, Msg> {
            container(
                row![
                    container(ui::line(
                        look,
                        Role::MonoSm,
                        Ink::Text3,
                        variable["key"].as_str().unwrap_or("").to_owned()
                    ))
                    .width(Length::Fixed(100.0))
                    .clip(true),
                    container(ui::line(
                        look,
                        Role::MonoSm,
                        Ink::Text,
                        shown_value(variable)
                    ))
                    .width(Length::Fill)
                    .clip(true),
                ]
                .spacing(ui::tokens::SP2),
            )
            .padding(Padding::from([ui::tokens::SP_H, ui::tokens::SP2]))
            .into()
        };
        let mut items = vec![ui::menu_group(look, format!("{title} · environment"))];
        items.extend(variables(active).map(row_of));
        items.push(ui::menu_separator(look));
        items.push(ui::menu_group(look, "Globals"));
        let globals = state
            .workspace
            .as_ref()
            .and_then(|workspace| workspace.get("globals"));
        items.extend(variables(globals).map(row_of));
        ui::menu(look, 340.0, items)
    });
    ui::hung_menu(
        ui::icon_btn(
            look,
            ui::icons::EYE,
            "Environment quick look",
            ui::IconSize::Md,
            open,
            Some(Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::QuickLook)))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    )
}
