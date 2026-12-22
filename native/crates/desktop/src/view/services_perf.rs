//! The Performance page: the local services, the chosen one's CPU and memory, and its requests.

use super::services::{act, button_width, view_act};
use super::services_perf_parts::{graph, requests};
use crate::app::{App, Msg};
use crate::services_pages::{perf_items_of, PerfItem, DB_PORTS};
use crate::services_ui::{self as service, Msg as ServicesMsg};
use crate::services_view::ViewMsg;
use crate::ui::{self, icons, Choice, Ink, Kind, Look, Role, Size};
use dawsha_services::dev_port_actions::format_uptime;
use dawsha_services::service_history::HistoryRange;
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Column, Space};
use iced::{Element, Length};

const RANGE_WIDTH: f32 = 180.0;
const RANGES: [HistoryRange; 3] = [
    HistoryRange::Minute,
    HistoryRange::FiveMinutes,
    HistoryRange::FifteenMinutes,
];

/// The range, pause and refresh controls of the header, and their width.
pub(super) fn performance_tools<'a>(app: &'a App, look: Look) -> (f32, Element<'a, Msg>) {
    let state = &app.services;
    let range = ui::select_field(
        &look,
        RANGES
            .iter()
            .map(|range| Choice::new(range.label(), range.label()))
            .collect(),
        state.performance.range().label(),
        RANGE_WIDTH,
        |label| {
            let range = RANGES
                .into_iter()
                .find(|range| range.label() == label)
                .unwrap_or_default();
            act(ServicesMsg::PerformanceRange(range))
        },
    );
    let (label, icon) = if state.performance.is_paused() {
        ("Resume", icons::PLAY)
    } else {
        ("Pause", icons::PAUSE)
    };
    let width = RANGE_WIDTH + button_width(label) + ui::tokens::H_MD + 2.0 * ui::tokens::SP2;
    let tools = row![
        range,
        ui::btn(&look, Kind::Default, label)
            .size(Size::Sm)
            .icon(icon)
            .on_press(act(ServicesMsg::TogglePerformancePause)),
        ui::icon_btn(
            &look,
            icons::REFRESH,
            "Refresh",
            ui::IconSize::Md,
            false,
            Some(act(ServicesMsg::Refresh)),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    (width, tools.into())
}

pub(super) fn performance<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    responsive(move |size| body(app, look, size.width)).into()
}

fn body<'a>(app: &'a App, look: Look, width: f32) -> Element<'a, Msg> {
    let state = &app.services;
    let items = perf_items_of(state.ports.as_ref(), &state.containers);
    let filter = state.view.filter.trim().to_lowercase();
    let shown: Vec<PerfItem> = items
        .iter()
        .filter(|item| {
            let port = item.port.map_or_else(String::new, |port| port.to_string());
            filter.is_empty()
                || format!("{} {} {port}", item.name, item.kind)
                    .to_lowercase()
                    .contains(&filter)
        })
        .cloned()
        .collect();
    let selected = shown
        .iter()
        .find(|item| state.perf_selected.as_deref() == Some(item.key.as_str()))
        .or_else(|| shown.first())
        .cloned();
    let side = side(app, look, items.len(), &shown, selected.as_ref());
    let main: Element<'a, Msg> = match &selected {
        Some(item) => {
            let narrow = width <= 1100.0;
            let pad = if narrow {
                ui::tokens::SP4
            } else {
                ui::tokens::SP6
            };
            ui::scroll(
                &look,
                container(main(app, look, item, narrow, width)).padding(pad),
            )
        }
        None => Space::new().width(Length::Fill).into(),
    };
    if width <= 700.0 {
        return column![container(side).height(200), ui::seam(&look), main].into();
    }
    let side_width = if width <= 1100.0 { 224.0 } else { 280.0 };
    row![container(side).width(side_width), main]
        .height(Length::Fill)
        .into()
}

fn side<'a>(
    app: &'a App,
    look: Look,
    total: usize,
    shown: &[PerfItem],
    selected: Option<&PerfItem>,
) -> Element<'a, Msg> {
    let state = &app.services;
    let mut list = Column::new().spacing(2);
    for item in shown {
        let database =
            item.container_id.is_some() || item.port.is_some_and(|port| DB_PORTS.contains(&port));
        let kind = match item.port {
            Some(port) => format!("{} :{port}", item.kind),
            None => item.kind.clone(),
        };
        list = list.push(
            ui::list_row(&look, item.name.clone())
                .lead(ui::Lead::Icon(if database {
                    icons::DATABASE
                } else {
                    icons::CPU
                }))
                .secondary(kind)
                .selected(selected.is_some_and(|chosen| chosen.key == item.key))
                .trailing(ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Accent,
                    if item.container_id.is_some() {
                        "Running"
                    } else {
                        "Listening"
                    },
                ))
                .on_press(act(ServicesMsg::PerfSelect(item.key.clone()))),
        );
    }
    if shown.is_empty() {
        let words = if total > 0 {
            "No services found.".to_string()
        } else {
            state.ports_error.clone().unwrap_or_else(|| {
                "No local services detected. Start a server or a container to watch it here."
                    .to_string()
            })
        };
        list = list
            .push(container(ui::tc(&look, Role::Body, Ink::Text2, words)).padding(ui::tokens::SP2));
    }
    let content = column![
        ui::tc(
            &look,
            Role::Secondary,
            Ink::Text2,
            format!("Local services · {total}")
        ),
        ui::field(&look, "Filter services", &state.view.filter)
            .compact()
            .on_input(|value| view_act(ViewMsg::PerfFilter(value))),
        ui::scroll(&look, list),
    ]
    .spacing(ui::tokens::SP2)
    .padding(ui::tokens::SP4);
    ui::sunk(&look, content, 0.0)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn main<'a>(
    app: &'a App,
    look: Look,
    item: &PerfItem,
    narrow: bool,
    width: f32,
) -> Element<'a, Msg> {
    let state = &app.services;
    let now = service::now_millis();
    let samples = state
        .history
        .window_range(&item.key, state.performance.range(), now);
    let live = if state.performance.is_paused() {
        "Paused"
    } else {
        "Live · 2s interval"
    };
    let mut title = row![container(ui::fit_line(
        &look,
        Role::PageTitle,
        Ink::Text,
        item.name.clone()
    ))
    .width(Length::Fill)]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    if let Some(port) = item.port {
        title = title.push(ui::tc(&look, Role::Mono, Ink::Working, format!(":{port}")));
    }
    title = title
        .push(ui::state_word(
            &look,
            Ink::Accent,
            if item.container_id.is_some() {
                "Running"
            } else {
                "Listening"
            }
            .to_string(),
        ))
        .push(ui::tc(&look, Role::Body, Ink::Text2, live));
    let mut facts = vec![item.kind.clone()];
    if let Some(pid) = item.pid {
        facts.push(format!("PID {pid}"));
    } else if let Some(id) = &item.container_id {
        facts.push(format!(
            "Container {}",
            id.chars().take(12).collect::<String>()
        ));
    }
    if let Some(started) = item.started_at {
        facts.push(format!("Up {}", format_uptime(now - started)));
    }
    let range = state.performance.range();
    let cpu = graph(look, &samples, range, true, narrow);
    let memory = graph(look, &samples, range, false, narrow);
    let graphs: Element<'a, Msg> = if width <= 700.0 {
        column![cpu, memory].spacing(ui::tokens::SP4).into()
    } else {
        row![cpu, memory].spacing(ui::tokens::SP4).into()
    };
    column![
        title,
        ui::tc(&look, Role::Body, Ink::Text2, facts.join("   ·   ")),
        graphs,
        requests(app, look, item),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}
