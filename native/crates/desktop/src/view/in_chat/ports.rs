//! The Dev ports section.

use super::section;
use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg, RowAction};
use crate::ui::{self, icons, Ink, Lead, Look};
use dawsha_services::dev_port_actions::{can_offer_stop, port_url, visible_ports};
use dawsha_services::dev_ports::DevPort;
use iced::widget::Column;
use iced::Element;

/// The dev servers the focused session holds.
pub(super) fn session_ports(app: &App) -> Vec<&DevPort> {
    let session = app
        .panes
        .get(app.focused)
        .map(|pane| pane.snapshot.session.0.to_string());
    app.services.ports.as_ref().map_or_else(Vec::new, |found| {
        visible_ports(&found.ports, false)
            .into_iter()
            .filter(|port| port.tab_id.is_some() && port.tab_id == session)
            .collect()
    })
}

pub(super) fn ports_section(app: &App, look: &Look) -> Element<'static, Msg> {
    let ports = session_ports(app);
    let mut content = Column::new().spacing(super::ROW_GAP);
    let count = ports.len().to_string();
    for port in ports {
        content = content.push(port_row(look, port, app.panel.session.ui.compact));
    }
    section(
        look,
        &app.panel.session,
        ChatCard::Ports,
        count,
        false,
        content,
    )
}

fn port_row(look: &Look, port: &DevPort, compact: bool) -> Element<'static, Msg> {
    let url = port_url(port);
    let mut entries = vec![
        ("Open in browser".into(), RowAction::Browser(url.clone())),
        (
            "Open in Dawsha's browser".into(),
            RowAction::InDawsha(url.clone()),
        ),
        ("Copy address".into(), RowAction::Copy(url.clone())),
    ];
    if can_offer_stop(port.noise, port.pid) {
        entries.push((String::new(), RowAction::Separator));
        let stop = RowAction::StopPort(port.pid, port.port);
        entries.push((format!("Stop {}…", port.name), stop));
    }
    let row = ui::list_row(look, format!("localhost:{}", port.port))
        .lead(Lead::Icon(icons::PLUG))
        .plain(Ink::Text)
        .slim(compact)
        .secondary(port.name.clone())
        .trailing(ui::icon_btn(
            look,
            icons::MORE,
            "More actions",
            ui::IconSize::Sm,
            false,
            Some(Msg::InChat(InChatMsg::Menu(entries.clone()))),
        ))
        .on_press(Msg::OpenExternal(url));
    let menu = Msg::InChat(InChatMsg::Menu(entries));
    ui::context_area(row, move |_, _| menu.clone()).into()
}
