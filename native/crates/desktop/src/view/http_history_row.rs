//! One past call as a row of a list, and the words a call is told by.

use super::super::super::http_response::{format_bytes, format_ms, status_hue};
use super::super::local;
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Element, Length};
use serde_json::Value;

pub(super) fn clock(entry: &Value) -> String {
    local(entry).map_or_else(String::new, |time| time.format("%H:%M").to_string())
}

pub(super) fn status_word(entry: &Value) -> String {
    entry["status"]
        .as_u64()
        .map_or_else(|| "err".to_owned(), |code| code.to_string())
}

pub(super) fn hue_of(entry: &Value) -> http_kit::Hue {
    entry["status"]
        .as_u64()
        .map_or(http_kit::Hue::Red, status_hue)
}

/// Who made the call, as a person reads it.
pub(super) fn caller(entry: &Value) -> String {
    if entry["runId"].is_string() {
        return "Runner".to_owned();
    }
    let caller = &entry["caller"];
    if caller["kind"] != "agent" {
        return "You".to_owned();
    }
    let mut agent: Vec<char> = caller["agent"]
        .as_str()
        .unwrap_or("agent")
        .chars()
        .collect();
    if let Some(first) = agent.first_mut() {
        *first = first.to_ascii_uppercase();
    }
    format!(
        "{} in {}",
        agent.into_iter().collect::<String>(),
        caller["title"]
            .as_str()
            .filter(|title| !title.is_empty())
            .unwrap_or("a session")
    )
}

/// A list narrower than this leaves out the time taken and the size, so who called stays readable.
pub(super) const NARROW: f32 = 300.0;

/// Time, the call or who made it, status, how long it took and its size.
pub(in crate::view) fn run_row<'a>(
    look: &Look,
    entry: &Value,
    selected: bool,
    address: bool,
    narrow: bool,
    on_press: Msg,
) -> Element<'a, Msg> {
    let text = |key: &str| entry[key].as_str().unwrap_or("").to_owned();
    let cell = |width: f32, content: Element<'a, Msg>| container(content).width(width);
    let mono = |words: String| -> Element<'a, Msg> {
        ui::line(look, Role::MonoSm, Ink::Text3, words).into()
    };
    let what: Element<'a, Msg> = if address {
        row![
            http_kit::method_word(look, entry["method"].as_str().unwrap_or("GET")),
            http_kit::elided(look, Role::MonoSm, Ink::Text, None, text("url")),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)
        .into()
    } else {
        http_kit::elided(look, Role::Secondary, Ink::Text2, None, caller(entry))
    };
    let content = row![
        cell(40.0, mono(clock(entry))),
        container(what).width(Length::Fill).clip(true),
        cell(
            32.0,
            http_kit::hued(look, hue_of(entry), status_word(entry))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    let right = iced::alignment::Horizontal::Right;
    let took = entry["totalMs"]
        .as_f64()
        .map_or_else(String::new, format_ms);
    let size = entry["bodyBytes"]
        .as_u64()
        .map_or_else(String::new, format_bytes);
    let content = content
        .push((!narrow).then(|| cell(60.0, mono(took)).align_x(right)))
        .push((!narrow).then(|| cell(56.0, mono(size)).align_x(right)));
    http_kit::tree_row(look, content, selected, ui::tokens::SP2, on_press)
}
