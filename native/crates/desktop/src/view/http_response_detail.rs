//! The content of the response tabs: headers and cookies, tests and timing.

use super::{format_ms, scroll};
use crate::app::http::response_tools::TestFilter;
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, http_kit::Hue, Ink, Look, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

#[path = "http_response_body.rs"]
pub(in crate::view) mod lines;
pub(super) use lines::body;

fn note<'a>(look: &Look, text: impl Into<String>) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Secondary, Ink::Text3, text.into()))
        .padding(ui::tokens::SP3)
        .into()
}

pub(in crate::view) fn pairs<'a>(
    look: &Look,
    rows: &[Value],
    keys: [&str; 2],
    nothing: &'static str,
) -> Element<'a, Msg> {
    if rows.is_empty() {
        return note(look, nothing);
    }
    let mut table = column![];
    for entry in rows {
        let text = |key: &str| entry[key].as_str().unwrap_or("").to_owned();
        table = table.push(http_kit::ruled(
            look,
            container(
                row![
                    container(http_kit::elided(
                        look,
                        Role::MonoSm,
                        Ink::Text2,
                        None,
                        text(keys[0])
                    ))
                    .width(Length::FillPortion(2)),
                    ui::tc(look, Role::MonoSm, Ink::Text, text(keys[1]))
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::FillPortion(3)),
                ]
                .spacing(ui::tokens::SP2),
            )
            .padding(Padding::from([6.0, ui::tokens::SP3])),
        ));
    }
    scroll(look, table)
}

/// The test results with the All, Passed and Failed choice above them.
pub(super) fn filtered_tests<'a>(
    state: &HttpState,
    look: &Look,
    tests: &[Value],
) -> Element<'a, Msg> {
    if tests.is_empty() {
        return test_rows(look, tests);
    }
    let chosen = state.tools.tests;
    let choice = |words: &str, filter: TestFilter| {
        (
            words.to_owned(),
            chosen == filter,
            Msg::Http(HttpMsg::FilterTests(filter)),
        )
    };
    let modes = http_kit::chips(
        look,
        vec![
            choice("All", TestFilter::All),
            choice("Passed", TestFilter::Passed),
            choice("Failed", TestFilter::Failed),
        ],
    );
    let shown: Vec<Value> = tests
        .iter()
        .filter(|test| {
            let passed = test["passed"].as_bool() == Some(true);
            chosen == TestFilter::All || (chosen == TestFilter::Passed) == passed
        })
        .cloned()
        .collect();
    let list: Element<'a, Msg> = if shown.is_empty() {
        note(look, "Nothing in this list.")
    } else {
        test_rows(look, &shown)
    };
    column![
        container(modes).padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2])),
        list
    ]
    .into()
}

pub(in crate::view) fn test_rows<'a>(look: &Look, tests: &[Value]) -> Element<'a, Msg> {
    if tests.is_empty() {
        return note(look, "No tests ran. Add pm.test calls in the Scripts tab.");
    }
    let mut list = column![];
    for test in tests {
        let passed = test["passed"].as_bool() == Some(true);
        let mut text = column![ui::t(
            look,
            Role::Body,
            test["name"].as_str().unwrap_or("Test").to_owned()
        )]
        .width(Length::Fill);
        if let Some(error) = test["error"].as_str() {
            text = text.push(ui::tc(look, Role::Caption, Ink::Danger, error.to_owned()));
        }
        list = list.push(http_kit::ruled(
            look,
            container(
                row![
                    container(http_kit::hued(
                        look,
                        if passed { Hue::Green } else { Hue::Red },
                        if passed { "PASS" } else { "FAIL" }
                    ))
                    .width(Length::Fixed(36.0)),
                    text
                ]
                .spacing(ui::tokens::SP2),
            )
            .padding(Padding::from([6.0, ui::tokens::SP3])),
        ));
    }
    scroll(look, list)
}

pub(in crate::view) fn timing<'a>(look: &Look, response: &Value) -> Element<'a, Msg> {
    let timing = &response["timing"];
    let total = timing["totalMs"].as_f64().unwrap_or(0.0).max(0.001);
    let phases = [
        ("Socket", "socketMs"),
        ("DNS lookup", "dnsMs"),
        ("TCP handshake", "tcpMs"),
        ("TLS handshake", "tlsMs"),
        ("Waiting (TTFB)", "ttfbMs"),
        ("Download", "downloadMs"),
    ];
    let mut list = column![].spacing(ui::tokens::SP2).padding(ui::tokens::SP3);
    let mut before = 0.0;
    for (label, key) in phases {
        let ms = timing[key].as_f64().unwrap_or(0.0);
        let part = |value: f64| http_kit::parts_of_thousand(value / total);
        list = list.push(
            row![
                container(ui::line(look, Role::Secondary, Ink::Text2, label))
                    .width(Length::Fixed(110.0)),
                http_kit::span_bar(look, part(before), part(ms)),
                container(ui::line(look, Role::MonoSm, Ink::Text, format_ms(ms)))
                    .width(Length::Fixed(70.0))
                    .align_x(Horizontal::Right),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center),
        );
        before += ms;
    }
    list = list.push(ui::line(
        look,
        Role::Secondary,
        Ink::Text3,
        format!(
            "Total {} · HTTP/{}",
            format_ms(total),
            response["httpVersion"].as_str().unwrap_or("1.1")
        ),
    ));
    scroll(look, list)
}
