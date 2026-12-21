//! The Services pages beside Overview: Containers with the log of the one picked, Environments with the variable names of the
//! project's `.env` files, and Performance with the CPU and memory of each dev server and running container.

use super::services_graph::Graph;
use super::services_lists::note;
use super::widgets::{bold, control, row_style};
use crate::app::Msg;
use crate::services_pages::{env_keys, env_page_count, env_slice, perf_items_of, PerfItem};
use crate::services_ui::{self as ui, Msg as ServicesMsg, ServicesState};
use crate::theme::Palette;
use dawsha_services::dev_port_actions::format_uptime;
use dawsha_services::service_history::HistoryRange;
use dawsha_services::service_resources::Container;
use iced::widget::{button, canvas, column, container, row, scrollable, text, Column, Row};
use iced::{Background, Color, Element, Length, Padding};

/// The width of the Performance graph in pixels.
const GRAPH_WIDTH: f64 = 420.0;
/// The height of the Performance graph in pixels.
const GRAPH_HEIGHT: f64 = 120.0;
/// The height of the Performance list and the container log in pixels.
const LIST_HEIGHT: f32 = 260.0;
/// The width of the Performance list in pixels.
const LIST_WIDTH: f32 = 230.0;
/// The height of the container log in pixels.
const LOG_HEIGHT: f32 = 200.0;
/// The sentence shown when no environment key is defined anywhere.
const NO_KEYS: &str = "No variables found in project .env files.";
/// The line that says only names are compared.
const NAMES_ONLY: &str = "Only variable names are compared. Values stay in the files.";

fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// The containers on this computer, each with its state and a button that shows its log below.
pub(super) fn containers_page(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let list = if let Some(error) = &state.docker_error {
        note(error.clone(), p)
    } else if state.containers.is_empty() {
        note(
            if state.containers_busy {
                "Reading containers…"
            } else {
                "No containers found on this computer."
            },
            p,
        )
    } else {
        state
            .containers
            .iter()
            .fold(Column::new().spacing(4), |list, container| {
                list.push(container_row(state, container, p))
            })
    };
    column![list, container_log(state, p)].spacing(12)
}

fn container_row<'a>(state: &ServicesState, container: &Container, p: Palette) -> Element<'a, Msg> {
    let selected = state.container_id.as_deref() == Some(container.id.as_str());
    let running = container.state == "running";
    let ports = if container.ports.is_empty() {
        "—".to_string()
    } else {
        container.ports.clone()
    };
    let action = button(text(if selected { "Showing" } else { "Logs" }).size(12))
        .padding(Padding::from([3.0, 9.0]))
        .style(move |_, status| control(p, status, selected))
        .on_press(act(ServicesMsg::ViewContainer(container.id.clone())));
    row![
        text(container.name.clone())
            .size(13)
            .font(bold())
            .color(p.text)
            .width(Length::FillPortion(3)),
        text(container.image.clone())
            .size(12)
            .color(p.text2)
            .width(Length::FillPortion(3)),
        text(container.state.clone())
            .size(12)
            .color(if running { p.working } else { p.err })
            .width(Length::FillPortion(2)),
        text(ports)
            .size(11)
            .color(p.text3)
            .width(Length::FillPortion(3)),
        action,
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn container_log(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    match (&state.container_id, &state.container_log) {
        (None, _) => note("Select a container to see its recent log here.", p).into(),
        (Some(_), None) => note("Reading the log…", p).into(),
        (Some(_), Some(Err(error))) => note(error.clone(), p).into(),
        (Some(_), Some(Ok(log))) if log.trim().is_empty() => {
            note("This container has not written any log lines yet.", p).into()
        }
        (Some(_), Some(Ok(log))) => container(
            scrollable(text(log.clone()).size(11).color(p.text2)).height(Length::Fixed(LOG_HEIGHT)),
        )
        .padding(Padding::from([6.0, 8.0]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.well)),
            ..container::Style::default()
        })
        .into(),
    }
}

/// The environment variable names of the folder's `.env` files, one row per name and one column per file.
pub(super) fn environments_page(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let Some(found) = state.discovered.as_ref() else {
        return note("Choose a folder to see its environment keys.", p);
    };
    let keys = env_keys(&found.environments);
    let mut body = Column::new().spacing(8).push(note(NAMES_ONLY, p));
    if let Some(error) = &found.env_error {
        body = body.push(note(error.clone(), p));
    }
    if keys.is_empty() {
        return body.push(note(NO_KEYS, p));
    }
    let pages = env_page_count(keys.len());
    let page = state.env_page.min(pages - 1);
    let header = found.environments.iter().fold(
        Row::new()
            .spacing(8)
            .push(cell("Variable".to_string(), p.text2)),
        |header, file| header.push(cell(file.file.clone(), p.text2)),
    );
    let mut table = Column::new().spacing(3).push(header);
    for key in env_slice(&keys, page) {
        let mut line = Row::new().spacing(8).push(cell(key.clone(), p.text));
        for file in &found.environments {
            let defined = file.keys.contains(key);
            let (label, color) = if defined {
                ("Defined", p.working)
            } else {
                ("Missing", p.text3)
            };
            line = line.push(cell(label.to_string(), color));
        }
        table = table.push(line);
    }
    let previous = button(text("Previous").size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((page > 0).then(|| act(ServicesMsg::EnvPage(page - 1))));
    let next = button(text("Next").size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((page + 1 < pages).then(|| act(ServicesMsg::EnvPage(page + 1))));
    let pager = row![
        previous,
        text(format!("Page {} of {pages}", page + 1))
            .size(12)
            .color(p.text2),
        next,
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    body.push(table).push(pager)
}

fn cell<'a>(label: String, color: Color) -> Element<'a, Msg> {
    text(label).size(12).color(color).width(Length::Fill).into()
}

/// The Performance page: the list of dev servers and containers on the left, the selected one's CPU and memory on the right.
pub(super) fn performance_page(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let items = perf_items_of(state.ports.as_ref(), &state.containers);
    let controls = performance_controls(state, p);
    if items.is_empty() {
        return Column::new().spacing(12).push(controls).push(note(
            "No local services detected. Start a server or a container to watch it here.",
            p,
        ));
    }
    let selected = state
        .perf_selected
        .as_deref()
        .and_then(|key| items.iter().find(|item| item.key == key))
        .or_else(|| items.first());
    let list = items.iter().fold(Column::new().spacing(4), |list, item| {
        list.push(perf_button(
            item,
            selected.is_some_and(|s| s.key == item.key),
            p,
        ))
    });
    let side = scrollable(list)
        .height(Length::Fixed(LIST_HEIGHT))
        .width(Length::Fixed(LIST_WIDTH));
    let main: Element<'_, Msg> = match selected {
        Some(item) => detail(state, item, p),
        None => note("Select a service to see its CPU and memory.", p).into(),
    };
    Column::new()
        .spacing(12)
        .push(controls)
        .push(row![side, main].spacing(16))
}

fn performance_controls(state: &ServicesState, p: Palette) -> Element<'static, Msg> {
    let ranges = [
        HistoryRange::Minute,
        HistoryRange::FiveMinutes,
        HistoryRange::FifteenMinutes,
    ]
    .into_iter()
    .fold(Row::new().spacing(4), |bar, range| {
        let selected = state.performance.range() == range;
        bar.push(
            button(text(range.label()).size(11))
                .padding(Padding::from([4.0, 8.0]))
                .style(move |_, status| control(p, status, selected))
                .on_press(act(ServicesMsg::PerformanceRange(range))),
        )
    });
    let pause_label = if state.performance.is_paused() {
        "Resume"
    } else {
        "Pause"
    };
    let status = if state.performance.is_paused() {
        "Paused"
    } else {
        "Live · 2s interval"
    };
    let pause = button(text(pause_label).size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press(act(ServicesMsg::TogglePerformancePause));
    row![ranges, pause, text(status).size(11).color(p.text3)]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
}

fn perf_button<'a>(item: &PerfItem, selected: bool, p: Palette) -> Element<'a, Msg> {
    let label = column![
        text(item.name.clone()).size(13).font(bold()).color(p.text),
        text(kind_line(item)).size(11).color(p.text3),
    ]
    .spacing(2);
    button(label)
        .padding(Padding::from([6.0, 10.0]))
        .width(Length::Fill)
        .style(move |_, status| row_style(p, status, selected))
        .on_press(act(ServicesMsg::PerfSelect(item.key.clone())))
        .into()
}

/// The image or command of an item, with its port when it publishes one.
fn kind_line(item: &PerfItem) -> String {
    match item.port {
        Some(port) => format!("{}  :{port}", item.kind),
        None => item.kind.clone(),
    }
}

fn detail(state: &ServicesState, item: &PerfItem, p: Palette) -> Element<'static, Msg> {
    let now = ui::now_millis();
    let latest = ui::latest_reading(&state.history, &item.key, now);
    let cpu = latest
        .and_then(|sample| sample.cpu)
        .map_or("—".to_string(), |value| format!("{value:.1}%"));
    let memory = latest.map_or("—".to_string(), |sample| {
        format!("{:.0} MB", sample.memory_mb)
    });
    let samples = state
        .history
        .window_range(&item.key, state.performance.range(), now);
    let lines = ui::graph_lines(&samples, GRAPH_WIDTH, GRAPH_HEIGHT);
    let stats = row![
        text(item.name.clone())
            .size(13)
            .font(bold())
            .width(Length::Fill),
        text(format!("CPU {cpu}")).size(12).color(p.text2),
        text(format!("Memory {memory}")).size(12).color(p.text2),
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center);
    let subtitle = text(subtitle(item, now)).size(11).color(p.text3);
    let graph = canvas(Graph {
        lines,
        cpu: p.accent,
        memory: p.working,
    })
    .width(Length::Fixed(GRAPH_WIDTH as f32))
    .height(Length::Fixed(GRAPH_HEIGHT as f32));
    column![stats, subtitle, graph]
        .spacing(8)
        .width(Length::Fill)
        .into()
}

/// What the item is: its process id or container id, and how long it has been up.
fn subtitle(item: &PerfItem, now: i64) -> String {
    let who = match (item.pid, item.container_id.as_deref()) {
        (Some(pid), _) => format!("PID {pid}"),
        (None, Some(id)) => format!("Container {}", id.chars().take(12).collect::<String>()),
        (None, None) => String::new(),
    };
    match item.started_at {
        Some(started) => format!("{who}   ·   Up {}", format_uptime(now - started)),
        None => who,
    }
}
