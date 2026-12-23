//! The request's section tabs and the editor of the open section.

use crate::app::http::{HttpMenu, HttpMsg, HttpState, RequestSection};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_field, http_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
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
    let mut wide = 0.0;
    for (_, label, count) in sections {
        wide += ui::text_width(label, Role::Body, None) + 2.0 * ui::tokens::SP2;
        if count > 0 {
            wide += ui::text_width(&count.to_string(), Role::Caption, None) + 16.0;
        }
    }
    let ground = look.p.surface;
    let strip_look = *look;
    let selected_tab = state.request_tab;
    let tabs = move || {
        let look = &strip_look;
        let mut tabs = row![];
        for (section, label, count) in sections {
            let selected = selected_tab == section;
            let pill =
                (count > 0).then(|| http_kit::count_pill(look, count.to_string(), look.p.text2));
            tabs = tabs.push(http_kit::pill_tab(
                look,
                None,
                Some(label.to_owned()),
                pill,
                selected,
                Msg::Http(HttpMsg::SetRequestSection(section)),
            ));
        }
        tabs.into()
    };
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
            RequestSection::Body => request_body::body(state, &look, size.height),
            RequestSection::Scripts => scripts_section(state, &look, size.height),
            RequestSection::Settings => scrolled(&look, request_forms::settings(state, &look)),
            RequestSection::History => history_section(state, &look),
        }
    })
    .into();
    column![
        container(http_kit::faded_strip(
            ground,
            wide,
            state.section_scroll,
            tabs,
            |at| Msg::Http(HttpMsg::SectionScrolled(at)),
        ))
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

fn scripts_section<'a>(state: &'a HttpState, look: &Look, height: f32) -> Element<'a, Msg> {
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
    let bar = container(
        row![phases, Space::new().width(Length::Fill), snippets]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center),
    )
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]));
    let editor = http_field::area(
        look,
        if state.script_phase {
            "// Runs before the request is sent"
        } else {
            "// Runs after the response arrives"
        },
        &state.script_editor,
        |action| Msg::Http(HttpMsg::ScriptEdit(action)),
        Length::Fixed((height - 72.0).max(120.0)),
    );
    let note = container(ui::line(
        look,
        Role::Caption,
        Ink::Text3,
        "Postman's pm.* API runs as-is, in a sandbox",
    ))
    .padding(Padding::from([ui::tokens::SP_H, ui::tokens::SP3]));
    column![http_kit::ruled(look, bar), scrolled(look, editor), note].into()
}

fn history_section<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP_H);
    let mut found = false;
    for (index, entry) in state.history.iter().enumerate() {
        if entry["requestId"].as_str() != state.request_id.as_deref() || state.request_is_new {
            continue;
        }
        found = true;
        let status = entry["status"].as_u64();
        let (color, label) = match status {
            Some(code) => (super::http_response::status_hue(code), code.to_string()),
            None => (http_kit::Hue::Red, "failed".to_owned()),
        };
        let content = row![
            container(http_kit::method_word(
                look,
                entry["method"].as_str().unwrap_or("GET")
            ))
            .width(Length::Fixed(36.0)),
            container(http_kit::hued(look, color, label)).width(Length::Fixed(44.0)),
            http_kit::elided(
                look,
                Role::MonoSm,
                Ink::Text2,
                None,
                entry["url"].as_str().unwrap_or("")
            ),
            ui::line(
                look,
                Role::MonoSm,
                Ink::Text3,
                entry["totalMs"]
                    .as_f64()
                    .map_or_else(String::new, super::http_response::format_ms)
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        rows = rows.push(http_kit::tree_row(
            look,
            content,
            false,
            ui::tokens::SP2,
            Msg::Http(HttpMsg::SelectHistory(index)),
        ));
    }
    if !found {
        return container(ui::empty(
            look,
            "No runs yet",
            "Every time this request is sent, it is listed here with its status and time.",
            Vec::new(),
        ))
        .into();
    }
    scrolled(look, container(rows).padding(ui::tokens::SP2).into())
}
