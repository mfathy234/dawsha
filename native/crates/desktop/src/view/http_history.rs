//! Draws recent HTTP calls for the native History section.

use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};
use serde_json::Value;

/// Builds the history list and selected response detail.
pub(super) fn history_page(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    let visible = state
        .history
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, entry)| matches_filter(entry, &state.history_search))
        .collect::<Vec<_>>();
    let selected_index = state
        .history_selected
        .and_then(|index| visible.iter().position(|(source, _)| *source == index))
        .unwrap_or(0);
    let selected = visible.get(selected_index).map(|(_, entry)| *entry);
    let mut list = column![ui::field(
        look,
        "Filter by URL, status or who",
        state.history_search.clone()
    )
    .search()
    .compact()
    .on_input(|value| Msg::Http(HttpMsg::HistorySearch(value))),]
    .spacing(ui::tokens::SP2);
    for (index, entry) in &visible {
        let request = entry.get("request").unwrap_or(&Value::Null);
        let method = string(request, "method")
            .or_else(|| string(entry, "method"))
            .unwrap_or("GET");
        let url = string(request, "url")
            .or_else(|| string(entry, "url"))
            .unwrap_or("");
        let response = entry.get("response").unwrap_or(&Value::Null);
        let status = response
            .get("status")
            .or_else(|| entry.get("status"))
            .map_or_else(|| "err".to_owned(), Value::to_string);
        list = list.push(
            ui::list_row(look, url.to_owned())
                .compact()
                .lead(ui::Lead::Element(
                    ui::method_chip(look, method.to_owned()).into(),
                ))
                .trailing(ui::chip(look, ui::Tone::Muted, status))
                .selected(state.history_selected == Some(*index))
                .on_press(Msg::Http(HttpMsg::SelectHistory(*index))),
        );
    }
    if visible.is_empty() {
        list = list.push(ui::empty_line(
            look,
            if state.history.is_empty() {
                "Nothing sent yet."
            } else {
                "No call matches these filters."
            },
        ));
    }
    let detail: Element<'static, Msg> = if let Some(entry) = selected {
        let request = entry.get("request").unwrap_or(&Value::Null);
        let response = entry.get("response").unwrap_or(&Value::Null);
        let method = string(request, "method")
            .or_else(|| string(entry, "method"))
            .unwrap_or("GET");
        let url = string(request, "url")
            .or_else(|| string(entry, "url"))
            .unwrap_or("");
        let status = response
            .get("status")
            .or_else(|| entry.get("status"))
            .map_or_else(|| "Request failed".to_owned(), |value| format!("{value}"));
        let body = serde_json::to_string_pretty(response).unwrap_or_else(|_| response.to_string());
        column![
            row![
                ui::chip(look, ui::Tone::Done, status),
                ui::tc(look, Role::MonoSm, Ink::Text2, format!("{method}  {url}")),
                Space::new().width(Length::Fill),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
            ui::scroll(look, ui::tc(look, Role::MonoSm, Ink::Text2, body)),
        ]
        .spacing(ui::tokens::SP3)
        .into()
    } else {
        ui::empty_line(look, "Select a call to see its response.")
    };
    let content = row![
        ui::card(look, list).width(Length::FillPortion(2)),
        ui::card(look, detail).width(Length::FillPortion(3)),
    ]
    .spacing(ui::tokens::SP3)
    .height(Length::Fill);
    column![
        ui::page_header(
            look,
            "History",
            Some(format!(
                "{} of {} calls · kept on this computer",
                visible.len(),
                state.history.len()
            )),
            vec![]
        ),
        ui::page(look, content),
    ]
    .into()
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn matches_filter(entry: &Value, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let request = entry.get("request").unwrap_or(&Value::Null);
    let method = string(request, "method")
        .or_else(|| string(entry, "method"))
        .unwrap_or("");
    let url = string(request, "url")
        .or_else(|| string(entry, "url"))
        .unwrap_or("");
    let status = entry
        .get("response")
        .and_then(|response| response.get("status"))
        .or_else(|| entry.get("status"))
        .map_or_else(|| "err".to_owned(), Value::to_string);
    format!("{method} {url} {status}")
        .to_lowercase()
        .contains(&needle)
}
