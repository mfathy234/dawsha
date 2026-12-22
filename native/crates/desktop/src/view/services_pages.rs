//! Services pages for containers, environment keys and performance, built with design system parts.

use super::services_graph::Graph;
use super::services_lists::note;
use crate::app::Msg;
use crate::services_pages::{env_keys, env_page_count, env_slice, perf_items_of, PerfItem};
use crate::services_ui::{self as service, Msg as ServicesMsg, ServicesState};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role, SegStyle, Tone};
use dawsha_services::dev_port_actions::format_uptime;
use dawsha_services::service_history::HistoryRange;
use dawsha_services::service_resources::Container;
use iced::widget::{canvas, column, row, Column, Row};
use iced::{Element, Length};

const GRAPH_WIDTH: f64 = 420.0;
const GRAPH_HEIGHT: f64 = 120.0;
const NO_KEYS: &str = "No variables found in project .env files.";
const NAMES_ONLY: &str = "Only variable names are compared. Values stay in the files.";
fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// Containers on this computer, with their state and selected container log.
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
            .fold(Column::new().spacing(ui::tokens::SP1), |list, item| {
                list.push(container_row(state, item, p))
            })
    };
    column![list, container_log(state, p)].spacing(ui::tokens::SP3)
}

fn container_row<'a>(state: &ServicesState, item: &Container, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let selected = state.container_id.as_deref() == Some(item.id.as_str());
    let ports = if item.ports.is_empty() {
        "—".to_string()
    } else {
        item.ports.clone()
    };
    let tone = match item.state.as_str() {
        "running" => Tone::Done,
        "failed" | "exited" => Tone::Error,
        _ => Tone::Muted,
    };
    ui::list_row(&look, item.name.clone())
        .secondary(format!("{} · {ports}", item.image))
        .trailing(ui::chip(&look, tone, item.state.clone()))
        .trailing(ui::icon_btn(
            &look,
            if selected {
                ui::icons::READING
            } else {
                ui::icons::TERMINAL
            },
            if selected { "Showing" } else { "Logs" },
            IconSize::Sm,
            selected,
            Some(act(ServicesMsg::ViewContainer(item.id.clone()))),
        ))
        .into()
}

fn container_log(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    match (&state.container_id, &state.container_log) {
        (None, _) => note("Select a container to see its recent log here.", p).into(),
        (Some(_), None) => ui::loading(&look, "Reading the log…"),
        (Some(_), Some(Err(error))) => ui::callout(&look, ui::Severity::Error, error.clone(), None),
        (Some(_), Some(Ok(log))) if log.trim().is_empty() => {
            note("This container has not written any log lines yet.", p).into()
        }
        (Some(_), Some(Ok(log))) => ui::card(
            &look,
            ui::scroll(&look, ui::t(&look, Role::MonoSm, log.clone())),
        )
        .into(),
    }
}

/// Environment variable names, with one column per discovered `.env` file.
pub(super) fn environments_page(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let look = Look::new(p);
    let Some(found) = state.discovered.as_ref() else {
        return note("Choose a folder to see its environment keys.", p);
    };
    let keys = env_keys(&found.environments);
    let mut body = Column::new().spacing(ui::tokens::SP2).push(ui::callout(
        &look,
        ui::Severity::Info,
        NAMES_ONLY,
        None,
    ));
    if let Some(error) = &found.env_error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if keys.is_empty() {
        return body.push(note(NO_KEYS, p));
    }
    let pages = env_page_count(keys.len());
    let page = state.env_page.min(pages - 1);
    let mut header =
        Row::new()
            .spacing(ui::tokens::SP2)
            .push(cell("Variable".to_string(), Ink::Text2, &look));
    for file in &found.environments {
        header = header.push(cell(file.file.clone(), Ink::Text2, &look));
    }
    let mut table = Column::new().spacing(ui::tokens::SP1).push(header);
    for key in env_slice(&keys, page) {
        let mut line =
            Row::new()
                .spacing(ui::tokens::SP2)
                .push(cell(key.clone(), Ink::Text, &look));
        for file in &found.environments {
            let (label, ink) = if file.keys.contains(key) {
                ("Defined", Ink::Done)
            } else {
                ("Missing", Ink::Text3)
            };
            line = line.push(cell(label.to_string(), ink, &look));
        }
        table = table.push(line);
    }
    let previous = ui::btn(&look, Kind::Default, "Previous")
        .on_press_maybe((page > 0).then(|| act(ServicesMsg::EnvPage(page - 1))));
    let next = ui::btn(&look, Kind::Default, "Next")
        .on_press_maybe((page + 1 < pages).then(|| act(ServicesMsg::EnvPage(page + 1))));
    let pager = row![
        previous,
        ui::t(
            &look,
            Role::Secondary,
            format!("Page {} of {pages}", page + 1)
        ),
        next
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .wrap();
    body.push(ui::card(&look, table)).push(pager)
}

fn cell<'a>(label: String, ink: Ink, look: &Look) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, ink, label)
        .width(Length::Fill)
        .into()
}

/// The performance range controls, selectable service list and CPU/memory graph.
pub(super) fn performance_page(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let items = perf_items_of(state.ports.as_ref(), &state.containers);
    let controls = performance_controls(state, p);
    if items.is_empty() {
        return Column::new()
            .spacing(ui::tokens::SP3)
            .push(controls)
            .push(note(
                "No local services detected. Start a server or a container to watch it here.",
                p,
            ));
    }
    let selected = state
        .perf_selected
        .as_deref()
        .and_then(|key| items.iter().find(|item| item.key == key))
        .or_else(|| items.first());
    let list = items
        .iter()
        .fold(Column::new().spacing(ui::tokens::SP1), |list, item| {
            list.push(perf_row(
                item,
                selected.is_some_and(|s| s.key == item.key),
                p,
            ))
        });
    let look = Look::new(p);
    let side = ui::card(&look, ui::scroll(&look, list)).width(Length::Fixed(230.0));
    let detail = selected.map_or_else(
        || note("Select a service to see its CPU and memory.", p).into(),
        |item| detail(state, item, p),
    );
    Column::new()
        .spacing(ui::tokens::SP3)
        .push(controls)
        .push(row![side, detail].spacing(ui::tokens::SP4))
}

fn performance_controls(state: &ServicesState, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let ranges = [
        HistoryRange::Minute,
        HistoryRange::FiveMinutes,
        HistoryRange::FifteenMinutes,
    ];
    let segmented = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        ranges
            .into_iter()
            .map(|range| {
                ui::segment(
                    range.label(),
                    state.performance.range() == range,
                    act(ServicesMsg::PerformanceRange(range)),
                )
            })
            .collect(),
    );
    let label = if state.performance.is_paused() {
        "Resume"
    } else {
        "Pause"
    };
    let status = if state.performance.is_paused() {
        "Paused"
    } else {
        "Live · 2s interval"
    };
    row![
        segmented,
        ui::btn(&look, Kind::Default, label).on_press(act(ServicesMsg::TogglePerformancePause)),
        ui::t(&look, Role::Caption, status)
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .wrap()
    .into()
}

fn perf_row<'a>(item: &PerfItem, selected: bool, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    ui::list_row(&look, item.name.clone())
        .secondary(kind_line(item))
        .selected(selected)
        .on_press(act(ServicesMsg::PerfSelect(item.key.clone())))
        .into()
}

fn kind_line(item: &PerfItem) -> String {
    match item.port {
        Some(port) => format!("{}  :{port}", item.kind),
        None => item.kind.clone(),
    }
}

fn detail(state: &ServicesState, item: &PerfItem, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = service::now_millis();
    let latest = service::latest_reading(&state.history, &item.key, now);
    let cpu = latest
        .and_then(|sample| sample.cpu)
        .map_or("—".to_string(), |value| format!("{value:.1}%"));
    let memory = latest.map_or("—".to_string(), |sample| {
        format!("{:.0} MB", sample.memory_mb)
    });
    let samples = state
        .history
        .window_range(&item.key, state.performance.range(), now);
    let graph = canvas(Graph {
        lines: service::graph_lines(&samples, GRAPH_WIDTH, GRAPH_HEIGHT),
        cpu: look.p.accent,
        memory: look.p.working,
    })
    .width(Length::Fill)
    .height(Length::Fixed(120.0));
    let activity = state
        .process_activity
        .as_ref()
        .filter(|(key, _)| key == &item.key)
        .map_or_else(
            || note("Select a service to see its process activity.", p),
            |(_, result)| match result {
                Ok(processes) if processes.is_empty() => {
                    note("No process activity is available.", p)
                }
                Ok(processes) => processes.iter().fold(
                    Column::new().spacing(ui::tokens::SP1),
                    |rows, process| {
                        rows.push(
                            ui::list_row(
                                &look,
                                format!("{}  ·  PID {}", process.name, process.pid),
                            )
                            .secondary(format!("{:.0} MB", process.memory_bytes / 1_048_576.0)),
                        )
                    },
                ),
                Err(error) => note(error.clone(), p),
            },
        );
    let summary = ui::card(
        &look,
        column![
            row![
                ui::t(&look, Role::CardTitle, item.name.clone()).width(Length::Fill),
                ui::t(&look, Role::Secondary, format!("CPU {cpu}")),
                ui::t(&look, Role::Secondary, format!("Memory {memory}"))
            ]
            .spacing(ui::tokens::SP3)
            .wrap(),
            ui::tc(&look, Role::Caption, Ink::Text3, subtitle(item, now)),
            graph
        ]
        .spacing(ui::tokens::SP2),
    );
    let live_http = live_http(state, item, &look);
    column![
        summary,
        live_http,
        ui::card(
            &look,
            column![ui::t(&look, Role::CardTitle, "Process activity"), activity,]
                .spacing(ui::tokens::SP2)
        ),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn live_http(state: &ServicesState, item: &PerfItem, look: &Look) -> Element<'static, Msg> {
    let (Some(pid), Some(port), Some(started_at)) = (item.pid, item.port, item.started_at) else {
        return ui::card(
            look,
            ui::t(
                look,
                Role::Secondary,
                "Live requests are available for local ASP.NET Core services.",
            ),
        )
        .into();
    };
    if !crate::live_requests::helper_available() {
        return ui::card(
            look,
            ui::t(
                look,
                Role::Secondary,
                "Live requests are not available in this build.",
            ),
        )
        .into();
    }
    let snapshot = state
        .live_requests
        .as_ref()
        .filter(|(key, _)| key == &item.key)
        .map(|(_, data)| data);
    let active = snapshot.is_some_and(|data| !data.closed);
    let button = if active || state.live_requests_busy {
        ui::btn(look, Kind::Default, "Stop live requests")
            .on_press(act(ServicesMsg::StopLiveRequests))
    } else {
        ui::btn(look, Kind::Default, "Live requests").on_press(act(
            ServicesMsg::LiveRequestsStart {
                key: item.key.clone(),
                pid,
                port,
                started_at,
            },
        ))
    };
    let status = snapshot
        .and_then(|data| data.error.as_deref())
        .unwrap_or(match snapshot {
            Some(data) if data.closed => "Live request feed unavailable. Refresh to retry.",
            Some(data) if data.active && data.output.is_empty() => {
                "Listening for new HTTP requests. Send a request to this port."
            }
            Some(data) if data.active => "Live · ASP.NET",
            Some(_) => "Starting the live request feed…",
            None => "Live requests are off.",
        });
    let output = snapshot.map_or_else(
        || ui::empty_line(look, status),
        |data| {
            let body = if data.output.is_empty() {
                ui::empty_line(look, status)
            } else {
                ui::scroll(look, ui::t(look, Role::MonoSm, data.output.clone()))
            };
            ui::card(look, body).into()
        },
    );
    ui::card(
        look,
        column![
            row![
                ui::t(look, Role::CardTitle, "Live requests").width(Length::Fill),
                button
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
            .wrap(),
            output
        ]
        .spacing(ui::tokens::SP2),
    )
    .into()
}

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
