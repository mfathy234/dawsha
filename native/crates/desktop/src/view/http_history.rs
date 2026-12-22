//! The History page: past calls by day, their filters and the kept response of the open one.

use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

use super::http_response::{detail, format_bytes, format_ms, status_hue};

const STATUSES: [(&str, &str); 6] = [
    ("", "Any status"),
    ("2", "2xx success"),
    ("3", "3xx redirect"),
    ("4", "4xx client error"),
    ("5", "5xx server error"),
    ("failed", "Failed or 4xx/5xx"),
];
const WHO: [(&str, &str); 4] = [
    ("", "Anyone"),
    ("you", "You"),
    ("agent", "Agents"),
    ("runner", "Runner"),
];
const TABS: [&str; 4] = ["Body", "Headers", "Tests", "Request as sent"];

fn who(entry: &Value) -> &'static str {
    if entry["runId"].is_string() {
        "runner"
    } else if entry["caller"]["kind"] == "agent" {
        "agent"
    } else {
        "you"
    }
}

fn shown(state: &HttpState, entry: &Value) -> bool {
    let status = entry["status"].as_u64();
    let status_fits = match state.history_status.as_str() {
        "" => true,
        "failed" => status.is_none_or(|code| code >= 400),
        class => status.is_some_and(|code| (code / 100).to_string() == class),
    };
    let method = entry["method"].as_str().unwrap_or("");
    if !status_fits
        || (!state.history_method.is_empty() && method != state.history_method)
        || (!state.history_who.is_empty() && who(entry) != state.history_who)
    {
        return false;
    }
    let needle = state.history_search.trim().to_lowercase();
    needle.is_empty()
        || format!(
            "{method} {} {} {}",
            entry["url"].as_str().unwrap_or(""),
            status.map_or_else(|| "err".to_owned(), |code| code.to_string()),
            who(entry),
        )
        .to_lowercase()
        .contains(&needle)
}

fn local(entry: &Value) -> Option<chrono::DateTime<chrono::Local>> {
    let at = entry["at"].as_i64()?;
    chrono::DateTime::from_timestamp_millis(at).map(|time| time.with_timezone(&chrono::Local))
}

fn day(entry: &Value) -> String {
    let Some(time) = local(entry) else {
        return "Earlier".to_owned();
    };
    let today = chrono::Local::now().date_naive();
    match (today - time.date_naive()).num_days() {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => time.format("%-d %B %Y").to_string(),
    }
}

fn filter<'a>(
    state: &HttpState,
    look: &Look,
    menu: HttpMenu,
    field: &'static str,
    items: Vec<(String, String)>,
    current: &str,
) -> Element<'a, Msg> {
    let label = items
        .iter()
        .find(|item| item.0 == current)
        .map_or_else(|| current.to_owned(), |item| item.1.clone());
    let open = state.menu == Some(menu);
    let popup = open.then(|| {
        let list = items
            .into_iter()
            .map(|(value, name)| {
                let selected = value == current;
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    name,
                    None,
                    selected,
                    Some(Msg::Http(HttpMsg::HistoryFilter(field, value))),
                )
            })
            .collect();
        ui::menu(look, 200.0, list)
    });
    ui::hung_menu(
        http_buttons::drop_button(
            look,
            None,
            label,
            Length::Shrink,
            Msg::Http(HttpMsg::ToggleMenu(Some(menu))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    )
}

/// Builds the history list and the selected call's detail.
pub(super) fn history_page<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let visible: Vec<(usize, &Value)> = state
        .history
        .iter()
        .enumerate()
        .filter(|(_, entry)| shown(state, entry))
        .collect();
    let selected = state
        .history_selected
        .and_then(|index| visible.iter().find(|item| item.0 == index))
        .or_else(|| visible.first())
        .copied();
    let count = format!(
        "{} of {} calls · kept on this computer",
        visible.len(),
        state.history.len()
    );
    let clear = ui::btn(look, Kind::DangerQuiet, "Clear history…").size(Size::Sm);
    let head = row![
        ui::line(look, Role::SectionTitle, Ink::Text, "History"),
        http_kit::elided(look, Role::Secondary, Ink::Text3, None, count),
        if state.history.is_empty() {
            clear
        } else {
            clear.on_press(Msg::Http(HttpMsg::AskClearHistory))
        },
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    let mut methods: Vec<String> = state
        .history
        .iter()
        .filter_map(|entry| entry["method"].as_str().map(str::to_owned))
        .collect();
    methods.sort();
    methods.dedup();
    let mut method_items = vec![(String::new(), "Any method".to_owned())];
    method_items.extend(methods.into_iter().map(|method| (method.clone(), method)));
    let fixed = |items: &[(&str, &str)]| {
        items
            .iter()
            .map(|(value, name)| ((*value).to_owned(), (*name).to_owned()))
            .collect::<Vec<_>>()
    };
    let filters = row![
        container(
            ui::field(
                look,
                "Filter by URL, status or who",
                state.history_search.clone()
            )
            .search()
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::HistorySearch(value)))
        )
        .width(Length::Fill),
        filter(
            state,
            look,
            HttpMenu::HistoryStatus,
            "status",
            fixed(&STATUSES),
            &state.history_status
        ),
        filter(
            state,
            look,
            HttpMenu::HistoryMethod,
            "method",
            method_items,
            &state.history_method
        ),
        filter(
            state,
            look,
            HttpMenu::HistoryWho,
            "who",
            fixed(&WHO),
            &state.history_who
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    let body: Element<'a, Msg> = match selected {
        Some((index, entry)) => row![
            container(list(look, &visible, index)).width(Length::FillPortion(2)),
            ui::card::seam_v(look),
            container(open_call(state, look, entry)).width(Length::FillPortion(3)),
        ]
        .height(Length::Fill)
        .into(),
        None => ui::page_fixed(ui::empty(
            look,
            "No call to show",
            if state.history.is_empty() {
                "Calls you or an agent send are kept here, with the response and the request as \
                 sent."
            } else {
                "No call matches these filters."
            },
            vec![ui::btn(look, Kind::Default, "Go to requests")
                .on_press(Msg::Http(HttpMsg::Navigate(
                    crate::app::http::HttpPage::Collections,
                )))
                .into()],
        )),
    };
    column![
        container(column![head, filters].spacing(ui::tokens::SP3))
            .padding([ui::tokens::SP3, ui::tokens::SP4]),
        ui::card::seam(look),
        body,
    ]
    .height(Length::Fill)
    .into()
}

fn list<'a>(look: &Look, visible: &[(usize, &Value)], open: usize) -> Element<'a, Msg> {
    let mut rows = column![];
    let mut heading = String::new();
    for (index, entry) in visible {
        let date = day(entry);
        if date != heading {
            rows = rows.push(
                container(ui::line(look, Role::Caption, Ink::Text3, date.clone())).padding(
                    Padding {
                        top: ui::tokens::SP2,
                        left: ui::tokens::SP2,
                        ..Padding::ZERO
                    },
                ),
            );
            heading = date;
        }
        let status = entry["status"].as_u64();
        let time = local(entry).map_or_else(String::new, |time| time.format("%H:%M").to_string());
        let content = row![
            ui::line(look, Role::MonoSm, Ink::Text3, time),
            container(http_kit::method_word(
                look,
                entry["method"].as_str().unwrap_or("GET")
            ))
            .width(Length::Fixed(36.0)),
            http_kit::elided(
                look,
                Role::MonoSm,
                Ink::Text,
                None,
                entry["url"].as_str().unwrap_or("")
            ),
            http_kit::hued(
                look,
                status.map_or(http_kit::Hue::Red, status_hue),
                status.map_or_else(|| "err".to_owned(), |code| code.to_string())
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        rows = rows.push(http_kit::tree_row(
            look,
            content,
            *index == open,
            ui::tokens::SP2,
            Msg::Http(HttpMsg::SelectHistory(*index)),
        ));
    }
    ui::scroll_sized(
        look,
        container(rows).padding(ui::tokens::SP2),
        Length::Fill,
        Length::Fill,
    )
}

fn open_call<'a>(state: &'a HttpState, look: &Look, entry: &Value) -> Element<'a, Msg> {
    let response = &entry["response"];
    let status = entry["status"].as_u64();
    let mut meta =
        vec![status.map_or_else(|| "Request failed".to_owned(), |code| code.to_string())];
    if let Some(ms) = entry["totalMs"].as_f64() {
        meta.push(format_ms(ms));
    }
    if let Some(bytes) = entry["bodyBytes"].as_u64() {
        meta.push(format_bytes(bytes));
    }
    let url = format!(
        "{} {}",
        entry["method"].as_str().unwrap_or("GET"),
        entry["url"].as_str().unwrap_or("")
    );
    let mut tabs = row![].spacing(ui::tokens::SP_H);
    for (index, label) in TABS.into_iter().enumerate() {
        tabs = tabs.push(http_kit::pill_tab(
            look,
            None,
            Some(label.to_owned()),
            None,
            state.history_tab == index,
            Msg::Http(HttpMsg::HistoryTab(index)),
        ));
    }
    let note = |text: &'static str| -> Element<'a, Msg> {
        container(ui::t(look, Role::Secondary, text))
            .padding(ui::tokens::SP3)
            .into()
    };
    let text = |content: String| -> Element<'a, Msg> {
        ui::scroll_sized(
            look,
            container(
                ui::tc(look, Role::MonoSm, Ink::Text, content)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .padding(ui::tokens::SP3),
            Length::Fill,
            Length::Fill,
        )
    };
    let rows = |key: &str| response[key].as_array().cloned().unwrap_or_default();
    let content: Element<'a, Msg> = if response.is_null() {
        note("No response was kept for this call.")
    } else if let Some(error) = response["error"].as_str() {
        text(error.to_owned())
    } else {
        match state.history_tab {
            0 => match response["bodyText"].as_str() {
                Some("") => note("The response had no body."),
                Some(body) => text(body.to_owned()),
                None => note("The body was not kept."),
            },
            1 => detail::pairs(look, &rows("headers"), ["key", "value"], "No headers."),
            2 => detail::test_rows(look, &rows("tests")),
            _ => {
                let sent = &response["sent"];
                let mut lines = format!(
                    "{} {}\n",
                    sent["method"].as_str().unwrap_or(""),
                    sent["url"].as_str().unwrap_or("")
                );
                for header in sent["headers"].as_array().into_iter().flatten() {
                    lines.push_str(&format!(
                        "{}: {}\n",
                        header["key"].as_str().unwrap_or(""),
                        header["value"].as_str().unwrap_or("")
                    ));
                }
                if let Some(body) = sent["bodyPreview"].as_str() {
                    lines.push('\n');
                    lines.push_str(body);
                }
                text(lines)
            }
        }
    };
    column![
        container(
            column![
                ui::line(look, Role::Label, Ink::Text, meta.join(" · ")),
                http_kit::elided(look, Role::MonoSm, Ink::Text2, None, url),
                row![tabs, Space::new().width(Length::Fill)],
            ]
            .spacing(ui::tokens::SP2)
        )
        .padding(Padding {
            top: ui::tokens::SP3,
            left: ui::tokens::SP3,
            right: ui::tokens::SP3,
            bottom: 0.0,
        }),
        ui::card::seam(look),
        content,
    ]
    .height(Length::Fill)
    .into()
}
