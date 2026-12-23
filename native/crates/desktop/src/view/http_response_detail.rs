//! The content of the response tabs: body, headers and cookies, tests and timing.

use super::{format_ms, scroll};
use crate::app::http::response_tools::TestFilter;
use crate::app::http::{HttpMsg, HttpState};
use crate::app::http_json::{Piece, Token};
use crate::app::Msg;
use crate::ui::{self, http_kit, http_kit::Hue, Ink, Look, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::{Rich, Span, Wrapping};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

fn note<'a>(look: &Look, text: &'static str) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Secondary, Ink::Text3, text))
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

pub(super) fn timing<'a>(look: &Look, response: &Value) -> Element<'a, Msg> {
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

fn coloured(look: &Look, pieces: &[Piece]) -> Vec<Span<'static, ()>> {
    pieces
        .iter()
        .map(|piece| {
            let color = match piece.token {
                Token::Plain => look.p.text2,
                Token::Key => http_kit::hue(look, Hue::Blue),
                Token::Text => http_kit::hue(look, Hue::Green),
                Token::Number => http_kit::hue(look, Hue::Amber),
                Token::Word => http_kit::hue(look, Hue::Purple),
            };
            Span::new(piece.text.clone()).color(color)
        })
        .collect()
}

/// The content type where there is room to read it, and nothing where only "…" would show.
fn content_type<'a>(look: &Look, kind: String) -> Element<'a, Msg> {
    let look = *look;
    iced::widget::responsive(move |size| {
        if size.width < ui::text_width("text/", Role::MonoSm, Some(ui::fonts::mono())) * 2.0 {
            return Space::new().into();
        }
        http_kit::elided(&look, Role::MonoSm, Ink::Text3, None, kind.clone())
    })
    .height(Length::Shrink)
    .into()
}

pub(super) fn body<'a>(state: &'a HttpState, look: &Look, response: &'a Value) -> Element<'a, Msg> {
    let kind = response["contentType"]
        .as_str()
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .to_owned();
    let modes = http_kit::chips(
        look,
        vec![
            (
                "Pretty".to_owned(),
                !state.response_raw,
                Msg::Http(HttpMsg::ToggleResponseRaw),
            ),
            (
                "Raw".to_owned(),
                state.response_raw,
                Msg::Http(HttpMsg::ToggleResponseRaw),
            ),
        ],
    );
    let bar = container(
        row![
            modes,
            content_type(look, kind),
            Space::new().width(Length::Fill),
            ui::icon_btn(
                look,
                ui::icons::COPY,
                "Copy body",
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(HttpMsg::CopyBody))
            ),
            ui::icon_btn(
                look,
                ui::icons::DOWNLOAD,
                "Save body to a file",
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(HttpMsg::SaveBody))
            )
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Vertical::Center),
    )
    .height(Length::Fixed(36.0))
    .padding(Padding::from([0.0, ui::tokens::SP2]))
    .align_y(Vertical::Center);
    let view = &state.response_view;
    let mut lines = column![].padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]));
    let search = state.tools.search.trim();
    let needle = (!search.is_empty() && !search.starts_with('$')).then(|| search.to_lowercase());
    let mut hits = 0;
    let mut skip = 0;
    for (at, pieces) in view.lines.iter().enumerate() {
        if at < skip {
            continue;
        }
        let end = view
            .ends
            .get(at)
            .copied()
            .flatten()
            .filter(|end| *end > at + 1);
        let folded = end.filter(|_| needle.is_none() && state.tools.folds.contains(&at));
        let found = needle.as_ref().is_some_and(|needle| {
            let text: String = pieces.iter().map(|p| p.text.as_str()).collect();
            let count = text.to_lowercase().matches(needle.as_str()).count();
            hits += count;
            count > 0
        });
        let mut spans = coloured(look, pieces);
        // Left-to-right mark first, so a line that starts with an Arabic key keeps its indentation.
        spans.insert(0, Span::new("\u{200E}"));
        if let Some(end) = folded {
            let inside = end - at - 1;
            let close: String = view.lines[end].iter().map(|p| p.text.trim()).collect();
            spans.push(Span::new(format!(" … {inside} lines {close}")).color(look.p.text3));
            skip = end + 1;
        }
        let text = Rich::with_spans(spans)
            .font(ui::fonts::mono())
            .size(ui::tokens::FS1)
            .wrapping(Wrapping::WordOrGlyph);
        let fold: Element<'a, Msg> = match end {
            Some(_) => ui::icon_btn(
                look,
                if folded.is_some() {
                    ui::icons::CHEVRON_RIGHT
                } else {
                    ui::icons::CHEVRON_DOWN
                },
                if folded.is_some() { "Open" } else { "Fold" },
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(HttpMsg::ToggleFold(at))),
            ),
            None => Space::new().into(),
        };
        let line = row![
            container(fold)
                .width(Length::Fixed(20.0))
                .height(Length::Fixed(18.0))
                .center_y(Length::Fixed(18.0)),
            text.width(Length::Fill),
        ];
        lines = lines.push(http_kit::matched(look, found, line.into()));
    }
    if view.lines.is_empty() {
        lines = lines.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "The body is empty.",
        ));
    }
    if view.hidden > 0 {
        lines = lines.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{} more lines. Copy the body to see them all.", view.hidden),
        ));
    }
    let answer: Option<Element<'a, Msg>> = if search.starts_with('$') {
        let found = view
            .json
            .as_ref()
            .and_then(|json| crate::app::http::response_tools::query_path(json, search));
        Some(match found {
            Some(value) => {
                let value = serde_json::to_string_pretty(value).unwrap_or_default();
                let value: String = value.chars().take(2000).collect();
                ui::tc(look, Role::MonoSm, Ink::Text, format!("{search} → {value}"))
                    .wrapping(Wrapping::WordOrGlyph)
                    .into()
            }
            None => ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("{search} matches nothing"),
            )
            .into(),
        })
    } else {
        needle.map(|_| {
            let words = if hits == 1 { "match" } else { "matches" };
            ui::tc(look, Role::Secondary, Ink::Text3, format!("{hits} {words}")).into()
        })
    };
    let field = ui::field(look, "Search or $.items[1]", state.tools.search.clone())
        .mono()
        .compact()
        .on_input(|text| Msg::Http(HttpMsg::ResponseSearch(text)));
    column![
        bar,
        container(field).padding(Padding::from([0.0, ui::tokens::SP2]))
    ]
    .push(
        answer.map(|answer| {
            container(answer).padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]))
        }),
    )
    .push(scroll(look, lines))
    .into()
}
