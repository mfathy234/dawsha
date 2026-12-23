//! The request's section tabs and the editor of the open section.

use super::http_more_tabs::{self, SectionTab};
use crate::app::http::code::CodeSlot;
use crate::app::http::{HttpMenu, HttpMsg, HttpState, RequestSection};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_kit, Ink, Look, Role};
use crate::view::http_code;
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

#[path = "http_request_auth.rs"]
mod request_auth;
#[path = "http_request_body.rs"]
mod request_body;
#[path = "http_request_forms.rs"]
mod request_forms;
#[path = "http_request_headers.rs"]
mod request_headers;
#[path = "http_request_tables.rs"]
mod request_tables;

/// Draws the section tabs and the open section in its well.
pub(super) fn request_section<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let request = serde_json::from_str::<Value>(&state.editor.text()).unwrap_or(Value::Null);
    let filled = |key: &str| {
        request[key].as_array().map_or(0, |rows| {
            rows.iter()
                .filter(|row| {
                    !row["key"].as_str().unwrap_or("").is_empty()
                        || !row["value"].as_str().unwrap_or("").is_empty()
                })
                .count()
        })
    };
    let scripts = ["preRequest", "postResponse"]
        .iter()
        .filter(|key| {
            request["scripts"][**key]
                .as_str()
                .is_some_and(|script| !script.trim().is_empty())
        })
        .count();
    let auto = request_headers::auto_headers(&request).len();
    let sections = [
        (
            RequestSection::Params,
            "Params",
            filled("params") + filled("pathVariables"),
        ),
        (RequestSection::Authorization, "Authorization", 0),
        (RequestSection::Headers, "Headers", filled("headers") + auto),
        (RequestSection::Body, "Body", 0),
        (RequestSection::Scripts, "Scripts", scripts),
        (RequestSection::Settings, "Settings", 0),
        (RequestSection::History, "History", 0),
    ];
    let tabs = sections
        .into_iter()
        .map(|(section, label, count)| SectionTab {
            label,
            count: (count > 0).then(|| count.to_string()),
            selected: state.request_tab == section,
            open: Msg::Http(HttpMsg::SetRequestSection(section)),
        })
        .collect();
    let look_copy = *look;
    let body: Element<'a, Msg> = responsive(move |size| {
        let look = look_copy;
        match state.request_tab {
            RequestSection::Params => {
                scrolled(&look, request_tables::params(state, &look, size.width))
            }
            RequestSection::Headers => {
                scrolled(&look, request_headers::headers(state, &look, size.width))
            }
            RequestSection::Authorization => {
                scrolled(&look, request_auth::authorization(state, &look, size.width))
            }
            RequestSection::Body => request_body::body(state, &look),
            RequestSection::Scripts => scripts_section(state, &look, size.width),
            RequestSection::Settings => scrolled(&look, request_forms::settings(state, &look)),
            RequestSection::History => super::http_history::request_history(state, &look),
        }
    })
    .into();
    column![
        container(http_more_tabs::strip(
            look,
            tabs,
            HttpMenu::RequestTabs,
            state.menu == Some(HttpMenu::RequestTabs),
        ))
        .height(Length::Fixed(34.0))
        .padding(Padding {
            bottom: 6.0,
            ..Padding::ZERO
        }),
        http_kit::fill(look.p.well, ui::tokens::R_CONTROL, body)
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn scrolled<'a>(look: &Look, content: Element<'a, Msg>) -> Element<'a, Msg> {
    ui::scroll_sized(look, content, Length::Fill, Length::Fill)
}

const SNIPPETS: [(&str, &str); 6] = [
    (
        "Status code is 200",
        "pm.test('Status is 200', () => pm.response.to.have.status(200))",
    ),
    (
        "Response time is below 500 ms",
        "pm.test('Response under 500 ms', () => pm.expect(pm.response.responseTime).to.be.below(500))",
    ),
    (
        "JSON value check",
        "pm.test('Has items', () => {\n  pm.expect(pm.response.json().items).to.be.an('array')\n})",
    ),
    (
        "Set an environment variable",
        "pm.environment.set('token', pm.response.json().access_token)",
    ),
    (
        "Use a collection variable",
        "pm.collectionVariables.set('lastId', pm.response.json().id)",
    ),
    (
        "Send another request",
        "pm.sendRequest('Auth/Get token (password)', (err, res) => {\n  pm.environment.set('token', res.json().access_token)\n})",
    ),
];

fn scripts_section<'a>(state: &'a HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
    let phases = http_kit::chips(
        look,
        vec![
            (
                "Post-response".to_owned(),
                !state.script_phase,
                Msg::Http(HttpMsg::ScriptPhase(false)),
            ),
            (
                "Pre-request".to_owned(),
                state.script_phase,
                Msg::Http(HttpMsg::ScriptPhase(true)),
            ),
        ],
    );
    let popup = (state.menu == Some(HttpMenu::Snippets)).then(|| {
        let items = SNIPPETS
            .iter()
            .map(|(label, code)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    *label,
                    None,
                    false,
                    Some(Msg::Http(HttpMsg::AppendScript((*code).to_owned()))),
                )
            })
            .collect();
        ui::menu(look, 300.0, items)
    });
    let snippets = ui::hung_menu(
        http_buttons::quiet(
            look,
            None,
            "Snippets",
            Some("▾"),
            state.menu == Some(HttpMenu::Snippets),
            Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Snippets))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    );
    // The bar wraps when it is narrow, as released, and the note goes first.
    let bar: Element<'a, Msg> = if width < 290.0 {
        column![
            phases,
            container(snippets)
                .width(Length::Fill)
                .align_right(Length::Fill)
        ]
        .spacing(ui::tokens::SP1)
        .into()
    } else {
        let note: Element<'a, Msg> = if width < 460.0 {
            iced::widget::Space::new().width(Length::Fill).into()
        } else {
            container(ui::line(
                look,
                Role::Caption,
                Ink::Text3,
                "Postman's pm.* API runs as-is, in a sandbox",
            ))
            .width(Length::Fill)
            .align_right(Length::Fill)
            .into()
        };
        row![phases, note, snippets]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center)
            .into()
    };
    let bar = container(bar).padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]));
    let editor = http_code::editor(
        state,
        look,
        CodeSlot::Script,
        if state.script_phase {
            "// Runs before the request is sent"
        } else {
            "// Runs after the response arrives"
        },
    );
    column![http_kit::ruled(look, bar), editor].into()
}
