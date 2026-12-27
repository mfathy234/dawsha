//! The Dev ports card.

use super::{card, empty};
use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg, RowAction};
use crate::ui::{self, icons, Lead, Look};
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

pub(super) fn ports_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let ports = session_ports(app);
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if ports.is_empty() {
        content = content
            .push(empty(look, "No dev servers running in this session."))
            .push(empty(
                look,
                "A server you start here shows up with its address.",
            ));
    }
    let count = if ports.is_empty() {
        String::new()
    } else {
        ports.len().to_string()
    };
    for port in ports {
        content = content.push(port_row(look, port));
    }
    card(
        look,
        &app.panel.session,
        ChatCard::Ports,
        count,
        false,
        content,
    )
}

fn port_row(look: &Look, port: &DevPort) -> Element<'static, Msg> {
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
