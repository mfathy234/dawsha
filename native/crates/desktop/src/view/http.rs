//! Draws the HTTP workspace, request editor, response and collection runner.

use crate::app::http::HttpMsg;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, Space};
use iced::{Element, Length};
use serde_json::Value;

/// Builds the HTTP workspace screen.
pub fn http_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.http;
    let look = Look::new(p);
    let mut sidebar = column![
        row![
            ui::tc(&look, Role::SectionTitle, Ink::Text, "Collections"),
            Space::new().width(Length::Fill),
            action("+ Collection", HttpMsg::AddCollection, &look)
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        row![
            action("Duplicate", HttpMsg::DuplicateCollection, &look),
            action("Delete collection…", HttpMsg::AskDeleteCollection, &look),
            action("+ Request", HttpMsg::AddRequest, &look)
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    ]
    .spacing(ui::tokens::SP3);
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
                sidebar = sidebar.push(
                    ui::list_row(&look, name.to_owned())
                        .selected(state.collection_id.as_deref() == Some(id))
                        .on_press(Msg::Http(HttpMsg::SelectCollection(id.to_owned()))),
                );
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
                                ui::list_row(&look, label)
                                    .light()
                                    .selected(state.request_id.as_deref() == Some(request_id))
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
    let side = ui::card(&look, ui::scroll(&look, sidebar))
        .width(Length::Fixed(265.0))
        .height(Length::Fill);
    let mut main = column![environment_picker(state, &look), state_banner(state, &look)]
        .spacing(ui::tokens::SP4);
    if state.loading {
        main = main.push(ui::loading(&look, "Loading HTTP workspace…"));
    } else if state.workspace.is_none() {
        main = main.push(ui::empty(
            &look,
            "HTTP workspace",
            "The HTTP workspace has no loaded data yet.",
            vec![ui::btn(&look, Kind::Primary, "Load workspace")
                .on_press(Msg::Http(HttpMsg::Load))
                .into()],
        ));
    } else if let Some(request) = selected_request(state) {
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET");
        let url = request.get("url").and_then(Value::as_str).unwrap_or("");
        main = main.push(
            row![
                ui::chip(&look, ui::Tone::Accent, method.to_owned()),
                ui::field(&look, "URL", url.to_owned()).label("URL").mono()
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
        main = main.push(request_tabs(request, &look));
        main = main.push(
            row![
                ui::btn(
                    &look,
                    if state.script_phase {
                        Kind::Primary
                    } else {
                        Kind::Default
                    },
                    "Pre-request"
                )
                .on_press(Msg::Http(HttpMsg::ScriptPhase(true))),
                ui::btn(
                    &look,
                    if !state.script_phase {
                        Kind::Primary
                    } else {
                        Kind::Default
                    },
                    "Post-response"
                )
                .on_press(Msg::Http(HttpMsg::ScriptPhase(false))),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
        main = main.push(ui::code_editor(
            &look,
            &state.script_editor,
            |action| Msg::Http(HttpMsg::ScriptEdit(action)),
            140.0,
        ));
        main = main.push(ui::code_editor(
            &look,
            &state.editor,
            |action| Msg::Http(HttpMsg::Edit(action)),
            260.0,
        ));
        if request.get("kind").and_then(Value::as_str) == Some("websocket") {
            main = main.push(websocket_panel(state, &look));
        }
        let send = if state.sending {
            ui::btn(&look, Kind::Primary, "Cancel").on_press(Msg::Http(HttpMsg::CancelSend))
        } else {
            ui::btn(&look, Kind::Primary, "Send")
                .icon(ui::icons::PLAY)
                .on_press(Msg::Http(HttpMsg::Send))
        };
        main = main.push(
            row![
                send,
                ui::btn(&look, Kind::Default, "Save request").on_press(Msg::Http(HttpMsg::Save)),
                ui::btn(&look, Kind::DangerQuiet, "Delete request…")
                    .on_press(Msg::Http(HttpMsg::AskDeleteRequest)),
                ui::field(
                    &look,
                    "Destination folder id (blank = collection)",
                    state.move_parent.clone()
                )
                .label("Move to folder")
                .on_input(|value| Msg::Http(HttpMsg::MoveParent(value))),
                ui::btn(&look, Kind::Default, "Move").on_press(Msg::Http(HttpMsg::MoveRequest)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
        main = main.push(response_panel(state, &look));
    } else {
        main = main.push(ui::empty(
            &look,
            "No request selected",
            "Add a request to this collection to get started.",
            vec![],
        ));
    }
    main = main.push(runner_panel(state, &look));
    main = main.push(mock_panel(state, &look));
    main = main.push(cookie_panel(state, &look));
    let content = row![side, ui::scroll(&look, main)]
        .spacing(ui::tokens::SP4)
        .height(Length::Fill);
    if let Some((_, preview)) = &state.delete_request {
        let name = selected_request(state)
            .and_then(|request| request.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Request");
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "request",
                name,
                &format!(
                    "This will delete {name} and {} stored item(s).",
                    preview.len()
                ),
                Msg::Http(HttpMsg::ConfirmDelete),
                Msg::Http(HttpMsg::CancelDelete),
            ),
            Msg::Http(HttpMsg::CancelDelete),
        );
    }
    if state.confirm_clear_cookies {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Clear,
                "cookie jar",
                "all cookies",
                "This removes all saved cookies.",
                Msg::Http(HttpMsg::ConfirmClearCookies),
                Msg::Http(HttpMsg::CancelClearCookies),
            ),
            Msg::Http(HttpMsg::CancelClearCookies),
        );
    }
    if let Some((_, name)) = &state.delete_collection {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "collection",
                name,
                "This deletes the collection and its requests.",
                Msg::Http(HttpMsg::ConfirmDeleteCollection),
                Msg::Http(HttpMsg::CancelDeleteCollection),
            ),
            Msg::Http(HttpMsg::CancelDeleteCollection),
        );
    }
    if let Some((_, name)) = &state.delete_environment {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "environment",
                name,
                "This removes the environment and its variables.",
                Msg::Http(HttpMsg::ConfirmDeleteEnvironment),
                Msg::Http(HttpMsg::CancelDeleteEnvironment),
            ),
            Msg::Http(HttpMsg::CancelDeleteEnvironment),
        );
    }
    content.into()
}

fn websocket_panel(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
    let connected = state.ws_session.is_some();
    let control = if connected {
        ui::btn(look, Kind::Default, "Disconnect").on_press(Msg::Http(HttpMsg::DisconnectWebSocket))
    } else {
        ui::btn(look, Kind::Primary, "Connect").on_press(Msg::Http(HttpMsg::ConnectWebSocket))
    };
    let mut rows = column![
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
    if state.ws_log.is_empty() {
        rows = rows.push(ui::empty_line(look, "Connect to see WebSocket messages."));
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
            rows = rows.push(ui::list_row(look, format!("{arrow}  {time}  {text}")));
        }
    }
    ui::section(look, "WebSocket messages", None, rows)
}

fn cookie_panel(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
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

fn request_tabs<'a>(request: &Value, look: &Look) -> Element<'a, Msg> {
    let Some(id) = request.get("id").and_then(Value::as_str) else {
        return row![].into();
    };
    let tabs = ["Params", "Headers", "Auth", "Body", "Settings"]
        .into_iter()
        .enumerate()
        .map(|(index, label)| {
            ui::tab(
                label,
                index == 0,
                Msg::Http(HttpMsg::SelectRequest(id.to_owned())),
            )
        })
        .collect();
    ui::tabs(look, true, tabs)
}

fn action(label: &str, message: HttpMsg, look: &Look) -> Element<'static, Msg> {
    ui::btn(look, Kind::Default, label.to_owned())
        .size(Size::Sm)
        .on_press(Msg::Http(message))
        .into()
}

fn environment_picker(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
    let mut picker = row![
        ui::tc(look, Role::Label, Ink::Text2, "Environment"),
        action("No environment", HttpMsg::SetEnvironment(None), look)
    ]
    .spacing(ui::tokens::SP2);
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
            picker = picker.push(action(
                name,
                HttpMsg::SetEnvironment(Some(id.clone())),
                look,
            ));
            picker = picker.push(action("Delete…", HttpMsg::AskDeleteEnvironment(id), look));
        }
    }
    picker.wrap().into()
}

fn state_banner(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
    if let Some(error) = &state.error {
        return ui::callout(look, ui::Severity::Error, error.clone(), None);
    }
    ui::chip(look, ui::Tone::Muted, "HTTP workspace").into()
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

fn response_panel(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
    if state.sending {
        return row![
            ui::chip(look, ui::Tone::Needs, "Sending…"),
            ui::btn(look, Kind::Default, "Cancel")
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::CancelSend))
        ]
        .spacing(ui::tokens::SP2)
        .into();
    }
    let Some(response) = &state.response else {
        return ui::empty_line(look, "Send the request to see its response.");
    };
    let status = response.get("status").map_or_else(
        || "Request failed".to_owned(),
        |value| format!("Status: {value}"),
    );
    let formatted = serde_json::to_string_pretty(response).unwrap_or_else(|_| response.to_string());
    let tests = response
        .get("tests")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let passed = tests
        .iter()
        .filter(|test| test.get("passed").and_then(Value::as_bool) == Some(true))
        .count();
    let failed = tests.len().saturating_sub(passed);
    let request_id = state.request_id.clone().unwrap_or_default();
    let tabs = ui::tabs(
        look,
        false,
        [
            "Body",
            "Cookies",
            "Headers",
            "Test results",
            "Timing",
            "Diff",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, label)| {
            ui::tab(
                label,
                index == 0,
                Msg::Http(HttpMsg::SelectRequest(request_id.clone())),
            )
        })
        .collect(),
    );
    let content = column![
        tabs,
        ui::scroll(look, ui::tc(look, Role::MonoSm, Ink::Text2, formatted))
    ]
    .spacing(ui::tokens::SP2);
    ui::card_headed(
        look,
        "Response",
        vec![
            ui::chip(
                look,
                if response.get("status").is_some() {
                    ui::Tone::Done
                } else {
                    ui::Tone::Error
                },
                status,
            )
            .into(),
            ui::chip(look, ui::Tone::Done, format!("{passed} passed")).into(),
            ui::chip(
                look,
                if failed == 0 {
                    ui::Tone::Muted
                } else {
                    ui::Tone::Error
                },
                format!("{failed} failed"),
            )
            .into(),
        ],
        content,
    )
    .into()
}

fn runner_panel(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
    let control = if state.running {
        ui::btn(look, Kind::Default, "Cancel collection run")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::CancelRun))
    } else {
        ui::btn(look, Kind::Default, "Run collection")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::RunCollection))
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
    ui::section(
        look,
        "Collection runner",
        None,
        row![
            ui::tc(look, Role::Secondary, Ink::Text3, details),
            Space::new().width(Length::Fill),
            control
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    )
}

fn mock_panel(state: &crate::app::http::HttpState, look: &Look) -> Element<'static, Msg> {
    let control = if let Some(server) = &state.mock_server {
        row![
            ui::chip(look, ui::Tone::Done, format!("127.0.0.1:{}", server.port)),
            ui::btn(look, Kind::Default, "Stop mock server").on_press(Msg::Http(HttpMsg::StopMock)),
        ]
        .spacing(ui::tokens::SP2)
        .wrap()
    } else {
        row![ui::btn(look, Kind::Default, "Start mock server")
            .on_press(Msg::Http(HttpMsg::StartMock))]
        .wrap()
    };
    let mut rows = column![control].spacing(ui::tokens::SP2);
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
    if hits.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            if state.mock_server.is_some() {
                "Waiting for the first call."
            } else {
                "Start the server to see calls."
            },
        ));
    } else {
        for hit in hits.into_iter().take(20) {
            rows = rows.push(ui::list_row(
                look,
                format!(
                    "{}  {}  {}  {}",
                    hit.method,
                    hit.path,
                    hit.status,
                    hit.example_name
                        .unwrap_or_else(|| "no example matches".to_owned())
                ),
            ));
        }
    }
    ui::section(look, "Mock server", None, rows)
}
