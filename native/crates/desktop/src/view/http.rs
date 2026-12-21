//! Draws the HTTP workspace, request editor, response and collection runner.

use crate::app::http::HttpMsg;
use crate::app::{App, Msg};
use crate::theme::Palette;
use iced::widget::{
    button, column, container, row, scrollable, text, text_editor, text_input, Space,
};
use iced::{Element, Length, Padding};
use serde_json::Value;

/// Builds the HTTP workspace screen.
pub fn http_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.http;
    let mut sidebar = column![
        row![
            text("Collections").size(17),
            Space::new().width(Length::Fill),
            action("+ Collection", HttpMsg::AddCollection, p)
        ]
        .spacing(8),
        row![
            action("Duplicate", HttpMsg::DuplicateCollection, p),
            action("+ Request", HttpMsg::AddRequest, p)
        ]
        .spacing(6),
    ]
    .spacing(10)
    .padding(12)
    .width(Length::Fixed(255.0));
    if let Some(workspace) = &state.workspace {
        if let Some(collections) = workspace.get("collections").and_then(Value::as_array) {
            for collection in collections {
                let id = collection
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let name = collection
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Collection");
                sidebar = sidebar.push(action(name, HttpMsg::SelectCollection(id.to_owned()), p));
                if state.collection_id.as_deref() == Some(id) {
                    if let Some(requests) = collection.get("requests").and_then(Value::as_object) {
                        for (request_id, request) in requests {
                            let label = format!(
                                "{}  {}",
                                request
                                    .get("method")
                                    .and_then(Value::as_str)
                                    .unwrap_or("GET"),
                                request
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Request")
                            );
                            sidebar = sidebar.push(
                                button(text(label).size(12))
                                    .padding(Padding::from([6.0, 8.0]))
                                    .width(Length::Fill)
                                    .style(move |_, status| {
                                        super::widgets::row_style(p, status, false)
                                    })
                                    .on_press(Msg::Http(HttpMsg::SelectRequest(
                                        request_id.clone(),
                                    ))),
                            );
                        }
                    }
                }
            }
        }
    }
    let sidebar = container(scrollable(sidebar))
        .width(Length::Fixed(265.0))
        .height(Length::Fill)
        .style(move |_| crate::view::widgets::surface(p.surface, None));
    let mut main = column![environment_picker(state, p), state_banner(state, p)]
        .spacing(10)
        .padding(14)
        .width(Length::Fill);
    if state.loading {
        main = main.push(text("Loading HTTP workspace…").size(14).color(p.text3));
    } else if state.workspace.is_none() {
        main = main.push(
            text("The HTTP workspace has no loaded data yet.")
                .size(14)
                .color(p.text3),
        );
        main = main.push(action("Load workspace", HttpMsg::Load, p));
    } else if let Some(request) = selected_request(state) {
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET");
        let url = request
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("Enter a URL in the JSON editor");
        main = main.push(text(format!("{method}  {url}")).size(15));
        main = main.push(
            text("Params · Headers · Auth · Body · Settings")
                .size(12)
                .color(p.text3),
        );
        main = main.push(
            text_editor(&state.editor)
                .on_action(|action| Msg::Http(HttpMsg::Edit(action)))
                .height(Length::FillPortion(5)),
        );
        main = main.push(
            row![
                action(
                    if state.sending { "Cancel" } else { "Send" },
                    if state.sending {
                        HttpMsg::CancelSend
                    } else {
                        HttpMsg::Send
                    },
                    p
                ),
                action("Save request", HttpMsg::Save, p),
                action("Delete request…", HttpMsg::AskDeleteRequest, p),
                text_input(
                    "Destination folder id (blank = collection)",
                    &state.move_parent
                )
                .on_input(|value| Msg::Http(HttpMsg::MoveParent(value)))
                .width(Length::Fixed(250.0)),
                action("Move", HttpMsg::MoveRequest, p)
            ]
            .spacing(8),
        );
        main = main.push(response_panel(state, p));
    } else {
        main = main.push(text("No request selected").size(18));
        main = main.push(
            text("Add a request to this collection to get started.")
                .size(13)
                .color(p.text3),
        );
    }
    main = main.push(runner_panel(state, p));
    let content = row![
        sidebar,
        container(scrollable(main))
            .width(Length::Fill)
            .height(Length::Fill)
    ]
    .height(Length::Fill);
    let mut layers = iced::widget::stack![content];
    if let Some((id, preview)) = &state.delete_request {
        let name = selected_request(state)
            .and_then(|request| request.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Request");
        let dialog = column![
            text(format!("Delete {name}?")).size(18),
            text(format!(
                "This will delete {name} and {} stored item(s).",
                preview.len()
            ))
            .size(13),
            row![
                action("Keep request", HttpMsg::CancelDelete, p),
                action(&format!("Delete {name}"), HttpMsg::ConfirmDelete, p)
            ]
            .spacing(10)
        ]
        .spacing(12)
        .padding(20);
        let _ = id;
        layers = layers.push(
            container(dialog)
                .width(Length::Fill)
                .height(Length::Fill)
                .center(Length::Fill)
                .style(move |_| crate::view::widgets::surface(p.bg, None)),
        );
    }
    layers.into()
}

fn action(label: &str, message: HttpMsg, p: Palette) -> Element<'static, Msg> {
    button(text(label.to_owned()).size(12))
        .padding(Padding::from([7.0, 10.0]))
        .style(move |_, status| super::widgets::control(p, status, false))
        .on_press(Msg::Http(message))
        .into()
}

fn environment_picker(state: &crate::app::http::HttpState, p: Palette) -> Element<'static, Msg> {
    let mut picker = row![text("Environment").size(12)].spacing(6);
    picker = picker.push(action("No environment", HttpMsg::SetEnvironment(None), p));
    if let Some(environments) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("environments"))
        .and_then(Value::as_array)
    {
        for environment in environments {
            let id = environment
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let name = environment
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Environment");
            picker = picker.push(action(name, HttpMsg::SetEnvironment(Some(id)), p));
        }
    }
    picker.into()
}

fn state_banner(state: &crate::app::http::HttpState, p: Palette) -> Element<'static, Msg> {
    if let Some(error) = &state.error {
        return text(error.clone()).size(13).color(p.err).into();
    }
    text("HTTP workspace").size(12).color(p.text3).into()
}

fn selected_request(state: &crate::app::http::HttpState) -> Option<&Value> {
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

fn response_panel(state: &crate::app::http::HttpState, p: Palette) -> Element<'static, Msg> {
    if state.sending {
        return row![
            text("Sending…").size(13).color(p.needs),
            action("Cancel", HttpMsg::CancelSend, p)
        ]
        .spacing(10)
        .into();
    }
    let Some(response) = &state.response else {
        return text("Send the request to see its response.")
            .size(13)
            .color(p.text3)
            .into();
    };
    let status = response.get("status").map_or_else(
        || "Request failed".to_owned(),
        |value| format!("Status: {value}"),
    );
    let formatted = serde_json::to_string_pretty(response).unwrap_or_else(|_| response.to_string());
    column![
        text(status).size(14),
        text("Response · headers · body · history")
            .size(12)
            .color(p.text3),
        scrollable(text(formatted).size(12)).height(Length::FillPortion(3))
    ]
    .spacing(8)
    .into()
}

fn runner_panel(state: &crate::app::http::HttpState, p: Palette) -> Element<'static, Msg> {
    let control = if state.running {
        action("Cancel collection run", HttpMsg::CancelRun, p)
    } else {
        action("Run collection", HttpMsg::RunCollection, p)
    };
    let details = state.progress.as_ref().map_or_else(
        || "Pick the current collection to run its requests.".to_owned(),
        |progress| {
            format!(
                "Collection run: {} of {} requests",
                progress.completed, progress.total
            )
        },
    );
    row![
        text(details).size(12).color(p.text3),
        Space::new().width(Length::Fill),
        control
    ]
    .spacing(8)
    .into()
}
