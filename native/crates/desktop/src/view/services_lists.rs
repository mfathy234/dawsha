//! The Services layout's lists: the selected service's CPU, memory and graph, the dev ports and the outdated packages.

use super::services_graph::Graph;
use super::widgets::{bold, control, surface};
use crate::app::Msg;
use crate::services_ui::{self as ui, Msg as ServicesMsg, ServicesState};
use crate::theme::Palette;
use dawsha_services::dev_port_actions::{can_offer_stop, format_uptime, visible_ports};
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::DevPort;
use iced::widget::{button, canvas, column, container, row, text, Column, Space};
use iced::{Element, Length, Padding};

/// The width of the graph in pixels; the points are scaled to this box.
const GRAPH_WIDTH: f64 = 420.0;
/// The height of the graph in pixels.
const GRAPH_HEIGHT: f64 = 96.0;
/// The most outdated packages listed at once.
const PACKAGE_ROWS: usize = 200;

fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// A titled block of the layout.
pub(super) fn section<'a>(title: &'a str, body: Column<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    column![
        text(title).size(13).font(bold()).color(p.text2),
        body.spacing(6)
    ]
    .spacing(8)
    .into()
}

/// A line of muted text inside a section.
pub(super) fn note<'a>(message: impl Into<String>, p: Palette) -> Column<'a, Msg> {
    Column::new().push(text(message.into()).size(12).color(p.text2))
}

/// The selected service: its status, CPU and memory now, and the graph of its recent samples.
pub(super) fn service_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let body = match (state.selected_command(), state.selected_run()) {
        (None, _) => note(
            "Select a service or start a project command to see its output here.",
            p,
        ),
        (Some(_), None) => note("Not running. Start it to see its CPU and memory here.", p),
        (Some(_), Some(run)) => {
            let now = ui::now_millis();
            let latest = ui::latest_reading(&state.history, &run.id, now);
            let cpu = latest
                .and_then(|s| s.cpu)
                .map_or("—".to_string(), |v| format!("{v:.1}%"));
            let memory = latest.map_or("—".to_string(), |s| format!("{:.0} MB", s.memory_mb));
            let samples = state.history.window(&run.id, ui::GRAPH_SECONDS, now);
            let lines = ui::graph_lines(&samples, GRAPH_WIDTH, GRAPH_HEIGHT);
            let stats = row![
                text(format!("{} · {}", run.name, ui::status_word(run.status)))
                    .size(12)
                    .width(Length::Fill),
                text(format!("CPU {cpu}")).size(12).color(p.text2),
                text(format!("Memory {memory}")).size(12).color(p.text2),
            ]
            .spacing(12);
            let graph = canvas(Graph {
                lines,
                cpu: p.accent,
                memory: p.working,
            })
            .width(Length::Fixed(GRAPH_WIDTH as f32))
            .height(Length::Fixed(GRAPH_HEIGHT as f32));
            column![stats, graph].spacing(8)
        }
    };
    section("Selected service", body, p)
}

/// The dev ports that are listening, with who started them and whether they conflict. Free this port asks first.
pub(super) fn ports_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let body = match (&state.ports, &state.ports_error) {
        (Some(snapshot), _) => ports_rows(snapshot, ui::now_millis(), p),
        (None, Some(error)) => note(error.clone(), p),
        (None, None) => note("Looking for local services…", p),
    };
    section("Dev ports", body, p)
}

fn ports_rows(snapshot: &PortsSnapshot, now: i64, p: Palette) -> Column<'_, Msg> {
    let ports = visible_ports(&snapshot.ports, false);
    if ports.is_empty() {
        return note("No local development servers detected.", p);
    }
    ports
        .into_iter()
        .fold(Column::new().spacing(4), |list, port| {
            list.push(port_row(port, snapshot, now, p))
        })
}

fn port_row<'a>(
    port: &'a DevPort,
    snapshot: &PortsSnapshot,
    now: i64,
    p: Palette,
) -> Element<'a, Msg> {
    let conflict = snapshot
        .conflicts
        .iter()
        .any(|c| c.port == port.port && c.holder_pid == port.pid);
    let owner = match (&port.run, &port.tab_id) {
        (Some(run), _) => run.name.as_str(),
        (None, Some(_)) => "Terminal",
        (None, None) => "External",
    };
    let uptime = port
        .started_at
        .map_or("—".to_string(), |at| format_uptime(now - at));
    let (state, state_color) = if conflict {
        ("Conflict", p.err)
    } else {
        ("Listening", p.working)
    };
    let mut line = row![
        text(port.name.clone())
            .size(12)
            .font(bold())
            .width(Length::Fill),
        text(owner).size(12).color(p.text2),
        text(format!("PID {}", port.pid)).size(12).color(p.text2),
        text(uptime).size(12).color(p.text2),
        text(state).size(12).color(state_color),
        text(format!(":{}", port.port)).size(12),
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center);
    if can_offer_stop(port.noise, port.pid) {
        line = line.push(
            button(text("Free this port").size(12))
                .padding(Padding::from([3.0, 9.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(ServicesMsg::FreePort(port.clone()))),
        );
    }
    container(line)
        .padding(Padding::from([6.0, 10.0]))
        .width(Length::Fill)
        .style(move |_| surface(p.surface, None))
        .into()
}

/// The package project's outdated packages, checked only when Check for updates is pressed. Update asks first.
pub(super) fn deps_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let Some(found) = state.discovered.as_ref() else {
        return section("Dependencies", note("Looking for package files…", p), p);
    };
    let Some(project) = found.projects.first() else {
        return section(
            "Dependencies",
            note(
                "No package.json, .NET project or requirements.txt in this project.",
                p,
            ),
            p,
        );
    };
    let check = button(
        text(if state.deps_busy {
            "Checking…"
        } else {
            "Check for updates"
        })
        .size(12),
    )
    .padding(Padding::from([4.0, 10.0]))
    .style(move |_, status| control(p, status, false))
    .on_press_maybe((!state.deps_busy).then_some(act(ServicesMsg::CheckPackages)));
    let head = row![
        text(project.label.clone())
            .size(12)
            .color(p.text2)
            .width(Length::Fill),
        check
    ]
    .align_y(iced::Alignment::Center);
    let body = match (&state.deps, &state.deps_error) {
        (_, Some(error)) => note(error.clone(), p),
        (None, None) => note("Nothing runs until you press Check for updates.", p),
        (Some(checked), None) if checked.packages.is_empty() => {
            note("Everything is up to date.", p)
        }
        (Some(checked), None) => packages_list(state, &checked.packages, p),
    };
    column![head, body].spacing(6).into()
}

fn packages_list<'a>(
    state: &ServicesState,
    packages: &'a [dawsha_services::deps_outdated::OutdatedPackage],
    p: Palette,
) -> Column<'a, Msg> {
    let mut list = Column::new().spacing(4);
    for package in packages.iter().take(PACKAGE_ROWS) {
        let from = package.current.as_deref().unwrap_or("—");
        list = list.push(
            row![
                pick_button(state, &package.name, p),
                text(package.name.clone())
                    .size(12)
                    .font(bold())
                    .width(Length::Fill),
                text(format!("{from} → {}", package.latest))
                    .size(12)
                    .color(p.text2),
                text(ui::bump_label(package.change)).size(12).color(p.text3),
            ]
            .spacing(12),
        );
    }
    let count = state.picked.len();
    let plural = if count == 1 { "package" } else { "packages" };
    let label = if count == 0 {
        "Update selected".to_string()
    } else {
        format!("Update {count} {plural}")
    };
    let busy = state.busy || state.deps_busy;
    list.push(Space::new().height(Length::Fixed(4.0))).push(
        button(text(label).size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press_maybe((!busy && count > 0).then_some(act(ServicesMsg::AskUpdate))),
    )
}

/// Picks a package for the next update, or drops the pick; the label shows which.
fn pick_button<'a>(state: &ServicesState, name: &str, p: Palette) -> Element<'a, Msg> {
    let picked = state.picked.iter().any(|item| item == name);
    button(text(if picked { "Picked" } else { "Pick" }).size(11))
        .padding(Padding::from([2.0, 8.0]))
        .style(move |_, status| control(p, status, picked))
        .on_press(act(ServicesMsg::TogglePackage(name.to_string())))
        .into()
}
