//! The pieces every table shares, and the table of local services with the followed one's details.

use super::services::{act, note, view_act};
use crate::app::services_view_ui::{address, followed_port, project_list};
use crate::app::{App, Msg};
use crate::services_ui::{self as service, Msg as ServicesMsg};
use crate::services_view::{port_key, ViewMsg};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use dawsha_services::dev_port_actions::{can_offer_stop, format_uptime, visible_ports};
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::DevPort;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{column, container, row, scrollable, Column, Row, Space};
use iced::{Element, Length, Padding};

pub(super) const ROW_HEIGHT: f32 = 50.0;
const HEAD_HEIGHT: f32 = 40.0;

/// The columns of the services table at a body `width` wide.
struct Columns {
    pad: f32,
    /// Source, PID and Uptime, shown when the body is wide.
    origin: bool,
    status: f32,
    port: f32,
    memory: Option<f32>,
}

fn columns(width: f32) -> Columns {
    let shape = |pad, status, port, memory| Columns {
        pad,
        origin: false,
        status,
        port,
        memory,
    };
    if width <= 670.0 {
        shape(10.0, 88.0, 56.0, None)
    } else if width <= 1060.0 {
        shape(10.0, 85.0, 54.0, Some(76.0))
    } else if width < 1070.0 {
        shape(SIDE, 104.0, 82.0, Some(92.0))
    } else {
        Columns {
            origin: true,
            ..shape(SIDE, 100.0, 74.0, Some(90.0))
        }
    }
}

pub(super) fn head_word<'a>(look: &Look, words: &'static str, width: Length) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Body, Ink::Text2, words))
        .width(width)
        .into()
}

pub(super) fn cell<'a>(content: impl Into<Element<'a, Msg>>, width: f32) -> Element<'a, Msg> {
    container(content)
        .width(Length::Fixed(width))
        .clip(true)
        .into()
}

/// The room beside a table's cells: the page title and the Run panel start at the same place.
pub(super) const SIDE: f32 = ui::tokens::SP4;

/// A sticky head over its own scrolling rows.
pub(super) fn table<'a>(
    look: &Look,
    head: Element<'a, Msg>,
    pad: f32,
    rows: Column<'a, Msg>,
) -> Element<'a, Msg> {
    // The bar's room is kept whether or not the rows scroll, so the titles stay over their values.
    let room = Padding::ZERO.right(ui::layout::LIST_BAR_ROOM);
    let bar = Scrollbar::new().width(6).scroller_width(6);
    let rows = scrollable(container(rows).padding(room))
        .direction(Direction::Vertical(bar))
        .height(Length::Fill);
    column![
        ui::card::region(
            look.p.chrome,
            container(head)
                .height(Length::Fixed(HEAD_HEIGHT))
                .align_y(Vertical::Center)
                .padding(
                    Padding::ZERO
                        .left(pad)
                        .right(pad + ui::layout::LIST_BAR_ROOM)
                ),
        )
        .width(Length::Fill),
        ui::seam(look),
        ui::layout::themed(look, rows),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// The table of local services, with the followed one's details beside it.
pub(super) fn overview<'a>(app: &'a App, look: Look, width: f32) -> Element<'a, Msg> {
    let state = &app.services;
    let Some(snapshot) = &state.ports else {
        let words = state
            .ports_error
            .clone()
            .unwrap_or_else(|| "Looking for local services…".to_string());
        return filled(note(&look, words));
    };
    let ports = visible_ports(&snapshot.ports, false);
    if ports.is_empty() {
        return filled(note(
            &look,
            "No local development servers detected. Start a server with Run commands or inspect all ports in Ports.",
        ));
    }
    let shape = columns(width);
    let mut head = Row::new()
        .spacing(10)
        .push(head_word(&look, "Local service", Length::Fill));
    if shape.origin {
        head = head
            .push(head_word(&look, "Source", Length::Fixed(120.0)))
            .push(head_word(&look, "PID", Length::Fixed(76.0)))
            .push(head_word(&look, "Uptime", Length::Fixed(86.0)));
    }
    head = head
        .push(head_word(&look, "Status", Length::Fixed(shape.status)))
        .push(head_word(&look, "Port", Length::Fixed(shape.port)));
    if let Some(memory) = shape.memory {
        head = head.push(head_word(&look, "Memory", Length::Fixed(memory)));
    }
    let now = service::now_millis();
    let rows = ports.iter().fold(Column::new(), |rows, port| {
        rows.push(service_row(app, look, port, snapshot, &shape, now))
            .push(ui::seam(&look))
    });
    let list = table(&look, head.into(), shape.pad, rows);
    let Some(current) = followed_port(app).filter(|_| app.services.container_id.is_none()) else {
        return list;
    };
    let aside = if width <= 1060.0 { 205.0 } else { 296.0 };
    let details = details(app, look, current, now);
    if width <= 670.0 {
        return column![
            list,
            ui::seam(&look),
            container(details).height(Length::FillPortion(1))
        ]
        .into();
    }
    row![
        list,
        ui::seam_v(&look),
        container(details).width(Length::Fixed(aside))
    ]
    .height(Length::Fill)
    .into()
}

pub(super) fn filled<'a>(content: Element<'a, Msg>) -> Element<'a, Msg> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub(super) fn owner(app: &App, port: &DevPort) -> Option<String> {
    port.run
        .as_ref()
        .map(|run| run.name.clone())
        .or_else(|| session_of(app, port).map(|index| app.panes[index].name.clone()))
}

fn session_of(app: &App, port: &DevPort) -> Option<usize> {
    let tab = port.tab_id.as_deref()?;
    app.panes
        .iter()
        .position(|pane| pane.snapshot.session.0.to_string() == tab)
}

fn service_row<'a>(
    app: &'a App,
    look: Look,
    port: &DevPort,
    snapshot: &PortsSnapshot,
    shape: &Columns,
    now: i64,
) -> Element<'a, Msg> {
    let conflict = snapshot
        .conflicts
        .iter()
        .any(|c| c.port == port.port && c.holder_pid == port.pid);
    let (tone, word) = if conflict {
        (ui::Tone::Needs, "Conflict")
    } else {
        (ui::Tone::Accent, "Listening")
    };
    let name = row![
        ui::well(&look, icons::TERMINAL),
        ui::fit_line(&look, Role::CardTitle, Ink::Text, port.name.clone()),
    ]
    .spacing(10)
    .align_y(Vertical::Center);
    let mut line = Row::new()
        .spacing(10)
        .align_y(Vertical::Center)
        .push(container(name).width(Length::Fill).clip(true));
    if shape.origin {
        let source = port.run.as_ref().map_or_else(
            || {
                if port.tab_id.is_some() {
                    "Terminal".to_string()
                } else {
                    "External".to_string()
                }
            },
            |run| run.name.clone(),
        );
        let uptime = port
            .started_at
            .map_or("—".to_string(), |at| format_uptime(now - at));
        line = line
            .push(cell(
                ui::fit_line(&look, Role::Body, Ink::Text2, source),
                120.0,
            ))
            .push(cell(
                ui::tc(&look, Role::Body, Ink::Text2, port.pid.to_string()),
                76.0,
            ))
            .push(cell(ui::tc(&look, Role::Body, Ink::Text2, uptime), 86.0));
    }
    let status = ui::chip(&look, tone, word).dot();
    line = line.push(cell(status, shape.status)).push(cell(
        ui::link(
            &look,
            format!(":{}", port.port),
            Msg::OpenExternal(address(port)),
        ),
        shape.port,
    ));
    if let Some(width) = shape.memory {
        let memory = app
            .services
            .view
            .usage
            .get(&port.pid)
            .map_or("—".to_string(), |(mb, _)| format!("{mb:.0} MB"));
        line = line.push(cell(ui::t(&look, Role::Body, memory), width));
    }
    let key = port_key(port);
    let selected = app.services.view.followed.as_deref() == Some(key.as_str());
    ui::table_row(
        &look,
        line,
        ROW_HEIGHT,
        shape.pad,
        selected,
        Some(view_act(ViewMsg::Follow(key))),
    )
}

fn details<'a>(app: &'a App, look: Look, port: &'a DevPort, now: i64) -> Element<'a, Msg> {
    let cpu = app
        .services
        .view
        .usage
        .get(&port.pid)
        .and_then(|(_, cpu)| *cpu)
        .map_or("—".to_string(), |cpu| format!("{cpu:.1}%"));
    let uptime = port
        .started_at
        .map_or("Unknown".to_string(), |at| format_uptime(now - at));
    let owned = owner(app, port);
    let fact = |name: &'static str, value: String| {
        row![
            ui::tc(&look, Role::Body, Ink::Text2, name),
            container(ui::fit_line(&look, Role::Body, Ink::Text, value))
                .width(Length::Fill)
                .align_x(Horizontal::Right),
        ]
        .spacing(ui::tokens::SP3)
    };
    let small = |label: &'static str, icon, kind, message| {
        Element::from(
            ui::btn(&look, kind, label)
                .size(Size::Sm)
                .icon(icon)
                .on_press(message),
        )
    };
    let mut actions = vec![
        small(
            "Open",
            icons::LINK_ON,
            Kind::Default,
            Msg::OpenExternal(address(port)),
        ),
        small(
            "Copy URL",
            icons::COPY,
            Kind::Default,
            view_act(ViewMsg::CopyAddress(address(port))),
        ),
    ];
    if can_offer_stop(port.noise, port.pid) {
        actions.push(small(
            "Stop…",
            icons::CLOSE,
            Kind::DangerQuiet,
            act(ServicesMsg::FreePort(port.clone())),
        ));
    }
    let projects = project_list(app);
    let has_run = port.run.as_ref().is_some_and(|run| {
        projects
            .iter()
            .any(|(folder, _)| crate::recent::same(folder, &run.project_id))
    });
    let link = if has_run {
        (
            "View logs",
            icons::READING,
            act(ServicesMsg::Page(service::Page::Logs)),
        )
    } else if let Some(index) = session_of(app, port) {
        (
            "Open session",
            icons::TERMINAL,
            view_act(ViewMsg::OpenSession(index)),
        )
    } else {
        (
            "Expand logs",
            icons::MAXIMIZE,
            act(ServicesMsg::Page(service::Page::Logs)),
        )
    };
    let body = column![
        ui::t(&look, Role::DialogTitle, port.name.as_str()),
        ui::tc(&look, Role::MonoSm, Ink::Working, address(port)),
        Space::new().height(ui::tokens::SP2),
        fact("Process ID", port.pid.to_string()),
        fact("Uptime", uptime),
        fact("CPU snapshot", cpu),
        fact(
            if port.run.is_some() {
                "Command"
            } else {
                "Session"
            },
            owned.unwrap_or_else(|| "Unlinked".to_string())
        ),
        Space::new().height(ui::tokens::SP2),
        Row::with_children(actions).spacing(ui::tokens::SP1).wrap(),
        ui::seam(&look),
        ui::btn(&look, Kind::Default, link.0)
            .size(Size::Sm)
            .icon(link.1)
            .fill()
            .on_press(link.2),
    ]
    .spacing(ui::tokens::SP3);
    ui::card::region(
        look.p.chrome,
        ui::scroll(&look, container(body).padding(18)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
