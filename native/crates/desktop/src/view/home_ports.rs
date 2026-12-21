//! Home's dev ports card: the dev servers listening on this computer, read by the same scanner as the Services layout, with who
//! started each one.

use crate::app::{App, Msg};
use crate::services_ui::now_millis;
use crate::theme::Palette;
use dawsha_services::dev_port_actions::{format_uptime, visible_ports};
use dawsha_services::dev_ports::DevPort;
use iced::widget::{column, row, text, Column, Container};
use iced::Length;

use super::home::card;
use super::services_lists::note;
use super::widgets::bold;

/// The most ports the card lists.
const LIST_MAX: usize = 8;
/// The width of the port number column in pixels.
const PORT_WIDTH: f32 = 72.0;

pub(super) fn ports_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let body = match (&app.services.ports, &app.services.ports_error) {
        (_, Some(error)) => note(error.clone(), p),
        (None, None) => note("Reading ports…", p),
        (Some(snapshot), None) => {
            let ports = visible_ports(&snapshot.ports, false);
            if ports.is_empty() {
                note("No dev servers running.", p)
            } else {
                ports
                    .iter()
                    .take(LIST_MAX)
                    .fold(Column::new().spacing(8), |list, port| {
                        list.push(port_row(port, p))
                    })
            }
        }
    };
    card("Dev ports", body, p)
}

fn port_row(port: &DevPort, p: Palette) -> iced::Element<'static, Msg> {
    let owner = match (&port.run, &port.tab_id) {
        (Some(run), _) => run.name.clone(),
        (None, Some(_)) => "Terminal".to_string(),
        (None, None) => "Outside Dawsha".to_string(),
    };
    let uptime = port
        .started_at
        .map(|started| format_uptime(now_millis() - started))
        .unwrap_or_default();
    row![
        text(format!(":{}", port.port))
            .size(13)
            .font(bold())
            .color(p.text)
            .width(Length::Fixed(PORT_WIDTH)),
        column![
            text(port.name.clone()).size(12).color(p.text),
            text(format!("{owner} · PID {} · {uptime}", port.pid))
                .size(11)
                .color(p.text3),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}
