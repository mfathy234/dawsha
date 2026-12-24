//! The History page: past calls by day, their filters and the kept response of the open one.

use crate::app::http::results::{fits, selected_call};
use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

#[path = "http_history_detail.rs"]
mod call_detail;
pub(super) use call_detail::request_history;
use call_detail::{open_call, run_row};

/// Narrower than this and the list stands above the open call.
const STACK_BELOW: f32 = 1040.0;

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
pub(super) fn local(entry: &Value) -> Option<chrono::DateTime<chrono::Local>> {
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
    let visible: Vec<&Value> = state
        .history
        .iter()
        .filter(|entry| fits(state, entry))
        .collect();
    let selected = selected_call(state);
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
        Some(entry) => panes(state, look, visible, entry),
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

/// The list beside the open call, or above it where the page is narrow.
fn panes<'a>(
    state: &'a HttpState,
    look: &Look,
    visible: Vec<&'a Value>,
    open: &'a Value,
) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |room| {
        let look = &look;
        let well = |content: Element<'a, Msg>| {
            http_kit::fill(look.p.well, ui::tokens::R_CONTROL, content)
                .width(Length::Fill)
                .height(Length::Fill)
        };
        let calls = well(list(look, &visible, open));
        let call = well(open_call(state, look, open));
        let both: Element<'a, Msg> = if room.width < STACK_BELOW {
            column![
                calls.height(Length::FillPortion(36)),
                call.height(Length::FillPortion(64))
            ]
            .spacing(14)
            .into()
        } else {
            row![
                calls.width(Length::FillPortion(2)),
                call.width(Length::FillPortion(3))
            ]
            .spacing(14)
            .into()
        };
        container(both)
            .padding([ui::tokens::SP3, ui::tokens::SP3])
            .into()
    })
    .into()
}

fn list<'a>(look: &Look, visible: &[&Value], open: &Value) -> Element<'a, Msg> {
    let mut rows = column![];
    let mut heading = String::new();
    for entry in visible {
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
        let id = entry["id"].as_str().unwrap_or("").to_owned();
        rows = rows.push(run_row(
            look,
            entry,
            entry["id"] == open["id"],
            true,
            false,
            Msg::Http(HttpMsg::SelectHistory(id)),
        ));
    }
    ui::scroll_sized(
        look,
        container(rows).padding(ui::tokens::SP2),
        Length::Fill,
        Length::Fill,
    )
}
