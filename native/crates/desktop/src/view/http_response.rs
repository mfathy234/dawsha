//! The response pane: its empty, sending, failed and answered states.

use super::http_more_tabs::{self, SectionTab};
use crate::app::http::{HttpMsg, HttpState, ResponseSection};
use crate::app::Msg;
use crate::ui::http_kit::{self, Hue};
use crate::ui::{self, http_buttons, Ink, Kind, Look, Role, Size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

#[path = "http_response_detail.rs"]
pub(super) mod detail;
use detail::{body, filtered_tests, pairs, timing};

#[path = "http_response_diff.rs"]
mod changes;

/// The colour of an HTTP status.
pub(super) fn status_hue(status: u64) -> Hue {
    match status {
        200..=299 => Hue::Green,
        300..=399 => Hue::Amber,
        _ => Hue::Red,
    }
}

/// `N ms` under a second, seconds above it.
pub(super) fn format_ms(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

pub(super) fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{}.{} KB", bytes / 1024, (bytes % 1024) * 10 / 1024)
    } else {
        format!(
            "{}.{} MB",
            bytes / 1_048_576,
            (bytes % 1_048_576) * 10 / 1_048_576
        )
    }
}

/// Builds the response panel for the active request.
pub(super) fn response_panel<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let content = if state.sending {
        sending(look)
    } else {
        match &state.response {
            None => empty(look),
            Some(response) => match response["error"].as_str() {
                Some(error) => failed(look, error, &state.tools.hint),
                None => answered(state, look, response),
            },
        }
    };
    http_kit::fill(look.p.well, ui::tokens::R_CONTROL, content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn centred<'a>(content: iced::widget::Column<'a, Msg>) -> Element<'a, Msg> {
    container(content.align_x(Horizontal::Center).spacing(ui::tokens::SP2))
        .padding(ui::tokens::SP5)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}

fn action<'a>(look: &Look, label: &'static str, message: HttpMsg) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, label)
        .size(Size::Sm)
        .on_press(Msg::Http(message))
        .into()
}

fn empty<'a>(look: &Look) -> Element<'a, Msg> {
    centred(column![
        ui::tc(
            look,
            Role::Label,
            Ink::Text2,
            "Send the request to see a response"
        ),
        container(
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "Ctrl+Enter sends. Paste a curl into the URL bar to import it."
            )
            .align_x(Horizontal::Center)
        )
        .max_width(360.0),
        row![
            action(look, "Send", HttpMsg::Send),
            action(look, "Open console", HttpMsg::ToggleConsole),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    ])
}

fn meta<'a>(look: &Look, items: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    http_kit::ruled(
        look,
        container(
            row(items)
                .spacing(ui::tokens::SP3)
                .align_y(Vertical::Center),
        )
        .height(Length::Fixed(38.0))
        .padding(Padding::from([0.0, ui::tokens::SP3]))
        .align_y(Vertical::Center),
    )
}

fn sending<'a>(look: &Look) -> Element<'a, Msg> {
    let line = |width| ui::skeleton(look, Length::Fixed(width), 10.0);
    column![
        meta(
            look,
            vec![
                http_kit::hued(look, Hue::Blue, "Sending…"),
                Space::new().width(Length::Fill).into(),
                http_buttons::quiet(
                    look,
                    None,
                    "Cancel",
                    Some("Esc"),
                    false,
                    Msg::Http(HttpMsg::CancelSend)
                ),
            ]
        ),
        column![line(220.0), line(300.0), line(260.0), line(180.0)]
            .spacing(ui::tokens::SP3)
            .padding(ui::tokens::SP3),
    ]
    .into()
}

fn failed<'a>(look: &Look, error: &str, hint: &str) -> Element<'a, Msg> {
    let first = error.lines().next().unwrap_or("The request failed.");
    column![
        meta(look, vec![http_kit::hued(look, Hue::Red, "Could not send")]),
        centred(column![
            ui::tc(look, Role::Label, Ink::Danger, first.to_owned()).align_x(Horizontal::Center),
            ui::tc(look, Role::Secondary, Ink::Text3, hint.to_owned()).align_x(Horizontal::Center),
            row![
                action(look, "Try again", HttpMsg::Send),
                action(
                    look,
                    "Switch environment",
                    HttpMsg::ToggleMenu(Some(crate::app::http::HttpMenu::Environment))
                ),
                action(look, "Open console", HttpMsg::ToggleConsole),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        ])
    ]
    .into()
}

fn cookies<'a>(look: &Look, rows: &[Value]) -> Element<'a, Msg> {
    let clear = container(
        ui::btn(look, Kind::Ghost, "Clear cookie jar…")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::AskClearCookies)),
    )
    .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP2]));
    let full: Vec<Value> = rows
        .iter()
        .map(|cookie| {
            let text = |key: &str| cookie[key].as_str().unwrap_or("");
            let mut about = vec![text("value").to_owned()];
            about.push(format!("{}{}", text("domain"), text("path")));
            about.push(cookie["expires"].as_str().unwrap_or("Session").to_owned());
            for (key, word) in [("httpOnly", "HttpOnly"), ("secure", "Secure")] {
                if cookie[key] == true {
                    about.push(word.to_owned());
                }
            }
            about.retain(|part| !part.is_empty());
            serde_json::json!({"name": text("name"), "about": about.join(" · ")})
        })
        .collect();
    column![
        container(pairs(
            look,
            &full,
            ["name", "about"],
            "This response set no cookies."
        ))
        .height(Length::Fill),
        clear
    ]
    .into()
}

fn rows_of<'a>(response: &'a Value, key: &str) -> &'a [Value] {
    response[key].as_array().map_or(&[], Vec::as_slice)
}

/// What the line above a response says and offers.
struct Answer {
    status: u64,
    text: String,
    time: Option<String>,
    size: Option<String>,
    example: bool,
    baseline: bool,
}

/// A narrow panel gives up the status words, then the time and size, so the two actions stay in reach.
fn answer_bar<'a>(look: &Look, answer: Answer) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |room| {
        let look = &look;
        let words = if room.width < 320.0 {
            answer.status.to_string()
        } else {
            format!("{} {}", answer.status, answer.text)
        };
        let mut items = vec![http_kit::status_pill(
            look,
            status_hue(answer.status),
            words,
        )];
        let facts = [&answer.time, &answer.size]
            .into_iter()
            .flatten()
            .map(|fact| Element::from(ui::line(look, Role::MonoSm, Ink::Text2, fact.clone())));
        let mut below = Vec::new();
        if room.width < 320.0 {
            below.extend(facts);
        } else {
            items.extend(facts);
        }
        items.push(Space::new().width(Length::Fill).into());
        let act = |icon, words: &'static str, on: bool, message: HttpMsg| {
            ui::icon_btn(
                look,
                icon,
                words,
                ui::IconSize::Sm,
                on,
                Some(Msg::Http(message)),
            )
        };
        if answer.example {
            items.push(act(
                ui::icons::SAVE,
                "Save as example",
                false,
                HttpMsg::SaveExample,
            ));
        }
        items.push(if answer.baseline {
            act(
                ui::icons::PIN,
                "Unpin baseline: stop comparing with the pinned response",
                true,
                HttpMsg::UnpinBaseline,
            )
        } else {
            act(
                ui::icons::PIN,
                "Pin as baseline: compare later responses of this request with this one",
                false,
                HttpMsg::PinBaseline,
            )
        });
        if below.is_empty() {
            return meta(look, items);
        }
        let line = |items: Vec<Element<'a, Msg>>| {
            row(items)
                .spacing(ui::tokens::SP2)
                .align_y(Vertical::Center)
        };
        http_kit::ruled(
            look,
            column![line(items), line(below)]
                .spacing(ui::tokens::SP1)
                .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2])),
        )
    })
    .height(Length::Shrink)
    .into()
}

fn answered<'a>(state: &'a HttpState, look: &Look, response: &'a Value) -> Element<'a, Msg> {
    let status = response["status"].as_u64().unwrap_or(0);
    let status_text = response["statusText"].as_str().unwrap_or("");
    let bar = answer_bar(
        look,
        Answer {
            status,
            text: status_text.to_owned(),
            time: response["timing"]["totalMs"].as_f64().map(format_ms),
            size: response["bodyBytes"].as_u64().map(format_bytes),
            example: state.request_tab_id.is_some(),
            baseline: state.diff.has_baseline,
        },
    );
    let tests = rows_of(response, "tests");
    let passed = tests
        .iter()
        .filter(|test| test["passed"].as_bool() == Some(true))
        .count();
    let counted = |count: usize| (count > 0).then(|| count.to_string());
    let sections = [
        (ResponseSection::Body, "Body", None),
        (
            ResponseSection::Cookies,
            "Cookies",
            counted(rows_of(response, "cookies").len()),
        ),
        (
            ResponseSection::Headers,
            "Headers",
            counted(rows_of(response, "headers").len()),
        ),
        (
            ResponseSection::Tests,
            "Test results",
            (!tests.is_empty()).then(|| format!("{passed}/{}", tests.len())),
        ),
        (ResponseSection::Timing, "Timing", None),
    ];
    // A tab with nothing to compare shows the body, and keeps its choice for the next response.
    let chosen = match (state.response_tab, &state.diff.view) {
        (ResponseSection::Diff, None) => ResponseSection::Body,
        (section, _) => section,
    };
    let mut sections = sections.to_vec();
    if let Some(diff) = &state.diff.view {
        let badge = if diff.differs { "changed" } else { "same" };
        sections.push((ResponseSection::Diff, "Diff", Some(badge.to_owned())));
    }
    let tabs = sections
        .into_iter()
        .map(|(section, label, count)| SectionTab {
            label,
            count,
            selected: chosen == section,
            open: Msg::Http(HttpMsg::SetResponseSection(section)),
        })
        .collect();
    let content: Element<'a, Msg> = match chosen {
        ResponseSection::Diff => changes::diff(state, look),
        ResponseSection::Headers => pairs(
            look,
            rows_of(response, "headers"),
            ["key", "value"],
            "No headers came back.",
        ),
        ResponseSection::Cookies => cookies(look, rows_of(response, "cookies")),
        ResponseSection::Tests => filtered_tests(state, look, tests),
        ResponseSection::Timing => timing(look, response),
        ResponseSection::Body | ResponseSection::Request => body(state, look, response),
    };
    column![
        bar,
        container(http_more_tabs::strip(
            look,
            tabs,
            crate::app::http::HttpMenu::ResponseTabs,
            state.menu == Some(crate::app::http::HttpMenu::ResponseTabs),
        ))
        .height(Length::Fixed(32.0))
        .padding(Padding {
            top: ui::tokens::SP1,
            right: ui::tokens::SP2,
            bottom: 0.0,
            left: ui::tokens::SP2,
        }),
        ui::card::seam(look),
        content
    ]
    .into()
}

pub(super) fn scroll<'a>(look: &Look, content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    ui::scroll_sized(look, content, Length::Fill, Length::Fill)
}
