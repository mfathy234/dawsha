//! Home's dev ports card: the dev servers listening on this computer, read by the same scanner as the Services layout, with who
//! started each one.

use crate::app::{App, Msg};
use crate::services_ui::{now_millis, Msg as ServicesMsg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role};
use dawsha_services::dev_port_actions::{format_uptime, visible_ports};
use dawsha_services::dev_ports::DevPort;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// The most ports the card lists.
const LIST_MAX: usize = 8;
/// The width of the port number column in pixels.
const PORT_WIDTH: f32 = 72.0;

pub(super) fn ports_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(error) = &app.services.ports_error {
        body = body.push(ui::card_failed(
            &look,
            error.clone(),
            Msg::Services(ServicesMsg::Refresh),
        ));
    }
    let Some(snapshot) = &app.services.ports else {
        if app.services.ports_error.is_none() {
            body = body.push(ui::card_loading(&look, ui::Shape::Lines));
        }
        return body.into();
    };
    let ports = visible_ports(&snapshot.ports, false);
    if ports.is_empty() {
        return body
            .push(ui::empty_line(&look, "No dev servers running."))
            .into();
    }
    ports
        .iter()
        .take(LIST_MAX)
        .fold(body, |list, port| list.push(port_row(&look, port)))
        .into()
}

fn port_row(look: &Look, port: &DevPort) -> Element<'static, Msg> {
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
        container(ui::tc(
            look,
            Role::Mono,
            Ink::Text,
            format!(":{}", port.port)
        ))
        .width(Length::Fixed(PORT_WIDTH)),
        column![
            ui::t(look, Role::Body, port.name.clone()),
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("{owner} · PID {} · {uptime}", port.pid)
            ),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .into()
}
