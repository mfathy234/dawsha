//! The Body section: the type picker and the editor that fits it.

use super::request_forms::{choice, section, with};
use super::request_tables::{self, Table};
use crate::app::http::code::CodeSlot;
use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::code_layout::{line_height, PAD_TOP};
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use crate::view::http_code;
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row};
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

/// Narrower than this, the variables go under the query.
const GRAPHQL_BESIDE: f32 = 560.0;

/// The Body section: the type on one line and the editor that fits it.
pub(super) fn body<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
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
    // Too narrow for one line, the types wrap, as released.
    let bar = http_kit::ruled(
        look,
        container(radios.wrap().vertical_spacing(8))
            .width(Length::Fill)
            .padding(Padding::from([10.0, ui::tokens::SP3])),
    );
    let content: Element<'a, Msg> = match kind {
        "raw" => raw_body(state, look, &body),
        "graphql" => graphql_body(state, look),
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

fn raw_body<'a>(state: &'a HttpState, look: &Look, body: &Value) -> Element<'a, Msg> {
    let language = body["language"].as_str().unwrap_or("json");
    let problem = state
        .body_editor
        .marks()
        .ranges
        .first()
        .and_then(|mark| mark.hover.clone())
        .unwrap_or_default();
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
        container(http_kit::elided(
            look,
            Role::Secondary,
            Ink::Danger,
            None,
            problem
        ))
        .width(Length::Fill),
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
    column![
        http_kit::ruled(
            look,
            container(tools)
                .height(Length::Fixed(38.0))
                .padding(Padding::from([0.0, ui::tokens::SP2]))
                .align_y(Vertical::Center),
        ),
        http_code::editor(state, look, CodeSlot::Body, "")
    ]
    .into()
}

/// The height of the label over an editor.
const PART_TITLE: f32 = 30.0;

/// Fewer lines than this each, and the two editors take turns.
const STACKED_LINES: f32 = 6.0;

/// The tallest height up to `room` that shows whole lines only.
fn whole_lines(room: f32) -> f32 {
    let line = line_height(http_code::FONT);
    PAD_TOP + ((room - PAD_TOP) / line).floor().max(1.0) * line
}

fn graphql_body<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |room| {
        let part = |label: &'static str, slot, hint| {
            let title = container(ui::line(&look, Role::Caption, Ink::Text3, label))
                .height(Length::Fixed(PART_TITLE))
                .align_y(Vertical::Center)
                .padding(Padding::from([0.0, ui::tokens::SP3]));
            column![title, http_code::editor(state, &look, slot, hint)]
        };
        if room.width >= GRAPHQL_BESIDE {
            return row![
                part("Query", CodeSlot::Query, "").width(Length::FillPortion(7)),
                ui::card::seam_v(&look),
                part("Variables", CodeSlot::Variables, "{ }").width(Length::FillPortion(5))
            ]
            .into();
        }
        let editors = room.height - 2.0 * PART_TITLE - 1.0;
        let lower = whole_lines(editors * 5.0 / 12.0);
        if lower >= PAD_TOP + STACKED_LINES * line_height(http_code::FONT) {
            let upper = whole_lines(editors - lower);
            return column![
                part("Query", CodeSlot::Query, "").height(Length::Fixed(PART_TITLE + upper)),
                ui::card::seam(&look),
                part("Variables", CodeSlot::Variables, "{ }")
                    .height(Length::Fixed(PART_TITLE + lower))
            ]
            .into();
        }
        let variables = state.graphql_variables_shown;
        let tab = |label: &str, on: bool, value: bool| {
            http_kit::pill_tab(
                &look,
                None,
                Some(label.to_owned()),
                None,
                on,
                Msg::Http(HttpMsg::ShowGraphqlVariables(value)),
            )
        };
        let tabs = container(
            row![
                tab("Query", !variables, false),
                tab("Variables", variables, true)
            ]
            .spacing(ui::tokens::SP_H),
        )
        .height(Length::Fixed(PART_TITLE))
        .padding(Padding::from([0.0, ui::tokens::SP2]));
        let (slot, hint) = if variables {
            (CodeSlot::Variables, "{ }")
        } else {
            (CodeSlot::Query, "")
        };
        column![
            tabs,
            container(http_code::editor(state, &look, slot, hint))
                .height(Length::Fixed(whole_lines(room.height - PART_TITLE)))
        ]
        .into()
    })
    .into()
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
            http_kit::elided(look, Role::MonoSm, Ink::Text2, None, note)
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Vertical::Center),
    )
    .padding(ui::tokens::SP3)
    .into()
}
