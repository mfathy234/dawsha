//! The Services overview lists: selected service metrics, dev ports and outdated packages.

use super::services_graph::Graph;
use crate::app::Msg;
use crate::services_ui::{self as service, Msg as ServicesMsg, ServicesState};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Kind, Look, Role, Tone};
use dawsha_services::dev_port_actions::{can_offer_stop, format_uptime, visible_ports};
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::DevPort;
use iced::widget::{canvas, column, row, Column};
use iced::{Element, Length};

const GRAPH_WIDTH: f64 = 420.0;
const GRAPH_HEIGHT: f64 = 96.0;
const PACKAGE_ROWS: usize = 200;
fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// A titled Services block with design system spacing and typography.
pub(super) fn section<'a>(title: &'a str, body: Column<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    ui::section(&Look::new(p), title, None, body)
}

/// A quiet status sentence inside a Services section.
pub(super) fn note<'a>(message: impl Into<String>, p: Palette) -> Column<'a, Msg> {
    Column::new().push(ui::empty_line(&Look::new(p), message))
}

/// The selected service's status, current CPU and memory, and recent graph.
pub(super) fn service_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let body: Element<'_, Msg> = match (state.selected_command(), state.selected_run()) {
        (None, _) => note(
            "Select a service or start a project command to see its output here.",
            p,
        )
        .into(),
        (Some(_), None) => note("Not running. Start it to see its CPU and memory here.", p).into(),
        (Some(_), Some(run)) => {
            let now = service::now_millis();
            let latest = service::latest_reading(&state.history, &run.id, now);
            let cpu = latest
                .and_then(|s| s.cpu)
                .map_or("—".to_string(), |v| format!("{v:.1}%"));
            let memory = latest.map_or("—".to_string(), |s| format!("{:.0} MB", s.memory_mb));
            let samples = state.history.window(&run.id, service::GRAPH_SECONDS, now);
            let graph = canvas(Graph {
                lines: service::graph_lines(&samples, GRAPH_WIDTH, GRAPH_HEIGHT),
                cpu: look.p.accent,
                memory: look.p.working,
            })
            .width(Length::Fill)
            .height(Length::Fixed(96.0));
            column![
                row![
                    ui::t(
                        &look,
                        Role::CardTitle,
                        format!("{} · {}", run.name, service::status_word(run.status))
                    )
                    .width(Length::Fill),
                    ui::t(&look, Role::Secondary, format!("CPU {cpu}")),
                    ui::t(&look, Role::Secondary, format!("Memory {memory}"))
                ]
                .spacing(ui::tokens::SP3),
                graph
            ]
            .spacing(ui::tokens::SP2)
            .into()
        }
    };
    ui::section(&look, "Selected service", None, body)
}

/// Dev ports and their owner, uptime and conflict state. Freeing a port asks first.
pub(super) fn ports_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let body = match (&state.ports, &state.ports_error) {
        (Some(snapshot), _) => ports_rows(snapshot, service::now_millis(), p),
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
        .fold(Column::new().spacing(ui::tokens::SP1), |list, port| {
            list.push(port_row(port, snapshot, now, p))
        })
}

fn port_row<'a>(
    port: &'a DevPort,
    snapshot: &PortsSnapshot,
    now: i64,
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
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
    let state = if conflict { "Conflict" } else { "Listening" };
    let tone = if conflict { Tone::Error } else { Tone::Done };
    let mut line = ui::list_row(&look, port.name.clone())
        .secondary(format!(
            "{owner} · PID {} · {uptime} · :{}",
            port.pid, port.port
        ))
        .trailing(ui::chip(&look, tone, state));
    line = line.trailing(ui::icon_btn(
        &look,
        ui::icons::LINK_ON,
        "Open in browser",
        IconSize::Sm,
        false,
        Some(Msg::OpenExternal(format!("http://127.0.0.1:{}", port.port))),
    ));
    if can_offer_stop(port.noise, port.pid) {
        line = line.trailing(ui::icon_btn(
            &look,
            ui::icons::CLOSE,
            "Free this port",
            IconSize::Sm,
            false,
            Some(act(ServicesMsg::FreePort(port.clone()))),
        ));
    }
    line = line.trailing(ui::icon_btn(
        &look,
        ui::icons::FOLDER,
        "Choose a service log file",
        IconSize::Sm,
        false,
        Some(act(ServicesMsg::ChooseServiceLog {
            pid: port.pid,
            port: port.port,
        })),
    ));
    line.into()
}

/// Outdated packages, checked on request; updates require the existing confirmation.
pub(super) fn deps_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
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
    let check = ui::btn(
        &look,
        Kind::Default,
        if state.deps_busy {
            "Checking…"
        } else {
            "Check for updates"
        },
    )
    .on_press_maybe((!state.deps_busy).then_some(act(ServicesMsg::CheckPackages)));
    let head = row![
        ui::t(&look, Role::Secondary, project.label.clone()).width(Length::Fill),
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
    column![head, body].spacing(ui::tokens::SP2).into()
}

fn packages_list<'a>(
    state: &ServicesState,
    packages: &'a [dawsha_services::deps_outdated::OutdatedPackage],
    p: Palette,
) -> Column<'a, Msg> {
    let look = Look::new(p);
    let mut list = Column::new().spacing(ui::tokens::SP1);
    for package in packages.iter().take(PACKAGE_ROWS) {
        let from = package.current.as_deref().unwrap_or("—");
        let picked = state.picked.iter().any(|item| item == &package.name);
        list = list.push(
            ui::list_row(&look, package.name.clone())
                .secondary(format!(
                    "{from} → {} · {}",
                    package.latest,
                    service::bump_label(package.change)
                ))
                .trailing(ui::icon_btn(
                    &look,
                    if picked {
                        ui::icons::CHECK
                    } else {
                        ui::icons::PLUS
                    },
                    if picked { "Picked" } else { "Pick" },
                    IconSize::Sm,
                    picked,
                    Some(act(ServicesMsg::TogglePackage(package.name.clone()))),
                )),
        );
    }
    let count = state.picked.len();
    let label = if count == 0 {
        "Update selected".to_string()
    } else {
        format!(
            "Update {count} {}",
            if count == 1 { "package" } else { "packages" }
        )
    };
    let enabled = !state.busy && !state.deps_busy && count > 0;
    list.push(
        ui::btn(&look, Kind::Primary, label)
            .on_press_maybe(enabled.then_some(act(ServicesMsg::AskUpdate))),
    )
}
