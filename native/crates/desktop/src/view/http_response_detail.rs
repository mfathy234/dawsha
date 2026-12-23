//! The content of the response tabs: body, headers and cookies, tests and timing.

use super::{format_ms, scroll};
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
    for pieces in &view.lines {
        lines = lines.push(
            Rich::with_spans(coloured(look, pieces))
                .font(ui::fonts::mono())
                .size(ui::tokens::FS1)
                .wrapping(Wrapping::WordOrGlyph),
        );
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
    column![bar, scroll(look, lines)].into()
}
