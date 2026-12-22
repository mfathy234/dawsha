//! The Body section: the type picker and the editor that fits it.

use super::request_forms::{choice, section, with};
use super::request_tables::{self, Table};
use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_field, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

const LANGUAGES: [(&str, &str); 5] = [
    ("text", "Text"),
    ("javascript", "JavaScript"),
    ("json", "JSON"),
    ("html", "HTML"),
    ("xml", "XML"),
];

fn body_kind(body: &Value, kind: &str) -> Msg {
    let mut next = body.clone();
    next["type"] = Value::String(kind.to_owned());
    let defaults: &[(&str, Value)] = match kind {
        "raw" => &[
            ("language", Value::String("json".to_owned())),
            ("text", Value::String(String::new())),
        ],
        "form" | "urlencoded" => &[("fields", Value::Array(Vec::new()))],
        "binary" => &[("file", Value::String(String::new()))],
        "graphql" => &[
            ("query", Value::String(String::new())),
            ("variables", Value::String(String::new())),
        ],
        _ => &[],
    };
    for (key, default) in defaults {
        if next.get(*key).is_none() {
            next[*key] = default.clone();
        }
    }
    Msg::Http(HttpMsg::SetSectionData(next.to_string()))
}

/// The Body section: the type on one line and the editor that fits it.
pub(super) fn body<'a>(state: &'a HttpState, look: &Look, height: f32) -> Element<'a, Msg> {
    let body = section(state);
    let kind = body["type"].as_str().unwrap_or("none");
    let mut radios = row![].spacing(14).align_y(Vertical::Center);
    for (value, label) in [
        ("none", "none"),
        ("form", "form-data"),
        ("urlencoded", "x-www-form-urlencoded"),
        ("raw", "raw"),
        ("binary", "binary"),
        ("graphql", "GraphQL"),
    ] {
        radios = radios.push(http_kit::radio(
            look,
            label,
            kind == value,
            body_kind(&body, value),
        ));
    }
    let bar = http_kit::ruled(
        look,
        container(http_kit::strip(radios))
            .height(Length::Fixed(36.0))
            .padding(Padding::from([0.0, ui::tokens::SP3]))
            .align_y(Vertical::Center),
    );
    let room = (height - 40.0).max(120.0);
    let content: Element<'a, Msg> = match kind {
        "raw" => raw_body(state, look, &body, room),
        "graphql" => graphql_body(state, look, room),
        "form" | "urlencoded" => {
            let table = if kind == "form" {
                Table::Form
            } else {
                Table::UrlEncoded
            };
            scroll(
                look,
                request_tables::table(state, look, &state.section_editor.text(), table, false),
            )
        }
        "binary" => binary_body(look, &body),
        _ => container(ui::empty(
            look,
            "No body",
            "This request is sent without a body.",
            Vec::new(),
        ))
        .into(),
    };
    column![bar, content].into()
}

fn scroll<'a>(look: &Look, content: Element<'a, Msg>) -> Element<'a, Msg> {
    ui::scroll_sized(look, content, Length::Fill, Length::Fill)
}

fn raw_body<'a>(state: &'a HttpState, look: &Look, body: &Value, room: f32) -> Element<'a, Msg> {
    let language = body["language"].as_str().unwrap_or("json");
    let text = body["text"].as_str().unwrap_or("");
    let problem = (language == "json"
        && !text.trim().is_empty()
        && serde_json::from_str::<Value>(text).is_err())
    .then_some("Not valid JSON yet");
    let picker = choice(
        state,
        look,
        HttpMenu::Language,
        language,
        &LANGUAGES,
        Length::Shrink,
        &|value| with(body, "language", Value::String(value.to_owned())),
    );
    let mut tools = row![
        ui::line(
            look,
            Role::Secondary,
            Ink::Danger,
            problem.unwrap_or_default()
        ),
        Space::new().width(Length::Fill),
        picker
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    if language == "json" {
        tools = tools.push(
            ui::btn(look, Kind::Ghost, "Beautify")
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::FormatJsonBody)),
        );
    }
    let editor = http_field::area(
        look,
        "Request body",
        &state.body_editor,
        |action| Msg::Http(HttpMsg::BodyTextEdit(action)),
        Length::Fixed((room - 40.0).max(100.0)),
    );
    column![
        container(tools)
            .height(Length::Fixed(38.0))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .align_y(Vertical::Center),
        scroll(look, editor)
    ]
    .into()
}

fn graphql_body<'a>(state: &'a HttpState, look: &Look, room: f32) -> Element<'a, Msg> {
    let height = Length::Fixed((room - 30.0).max(100.0));
    let title = |label: &'static str| {
        container(ui::line(look, Role::Caption, Ink::Text3, label))
            .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP3]))
    };
    let query = column![
        title("Query"),
        scroll(
            look,
            http_field::area(
                look,
                "query { }",
                &state.graphql_editor,
                |action| Msg::Http(HttpMsg::GraphqlQueryEdit(action)),
                height,
            )
        )
    ]
    .width(Length::FillPortion(7));
    let variables = column![
        title("Variables"),
        scroll(
            look,
            http_field::area(
                look,
                "{ }",
                &state.graphql_variables_editor,
                |action| Msg::Http(HttpMsg::GraphqlVariablesEdit(action)),
                height,
            )
        )
    ]
    .width(Length::FillPortion(5));
    row![query, ui::card::seam_v(look), variables].into()
}

fn binary_body<'a>(look: &Look, body: &Value) -> Element<'a, Msg> {
    let path = body["file"].as_str().unwrap_or("");
    let pick = ui::btn(
        look,
        Kind::Default,
        if path.is_empty() {
            "Choose file…"
        } else {
            "Change file…"
        },
    )
    .size(Size::Sm)
    .on_press(Msg::Http(HttpMsg::PickBodyFile));
    let note = if path.is_empty() {
        "The file is sent as the raw body.".to_owned()
    } else {
        path.to_owned()
    };
    container(
        row![
            pick,
            container(ui::line(look, Role::MonoSm, Ink::Text2, note))
                .width(Length::Fill)
                .clip(true)
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Vertical::Center),
    )
    .padding(ui::tokens::SP3)
    .into()
}
