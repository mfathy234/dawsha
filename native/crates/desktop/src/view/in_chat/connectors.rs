//! The Connectors card.

use super::{card, clock, empty, live_dot};
use crate::app::{Msg, SettingsSection};
use crate::panel::{ChatCard, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Ink, Lead, Look, Role, Tone};
use dawsha_agents::inventory::ConnectorUse;
use iced::widget::{container, Column};
use iced::Element;

/// How long "Sent /mcp" stands instead of the Reconnect button.
const SENT: std::time::Duration = std::time::Duration::from_secs(4);

pub(super) fn connectors_card(look: &Look, state: &SessionState) -> Element<'static, Msg> {
    let inventory = &state.inventory;
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if inventory.connectors.is_empty() && inventory.failed_servers.is_empty() {
        content = content.push(empty(look, "No connectors used yet."));
    }
    for entry in &inventory.connectors {
        content = connector(look, state, entry, content);
    }
    let sent = state.ui.mcp_sent.is_some_and(|at| at.elapsed() < SENT);
    for server in &inventory.failed_servers {
        let reconnect: Element<'static, Msg> = if sent {
            ui::tc(look, Role::Caption, Ink::Text3, "Sent /mcp").into()
        } else {
            ui::btn(look, ui::Kind::Default, "Reconnect")
                .size(ui::Size::Sm)
                .on_press(Msg::InChat(InChatMsg::Do(RowAction::Reconnect)))
                .into()
        };
        let mut row = ui::list_row(look, server.name.clone())
            .lead(Lead::Icon(icons::LINK_DROPPED))
            .trailing(reconnect);
        if !server.error.is_empty() {
            row = row.secondary(server.error.clone());
        }
        content = content.push(row);
    }
    content = footer(look, !inventory.failed_servers.is_empty(), content);
    let calls: usize = inventory.connectors.iter().map(|entry| entry.calls).sum();
    let count = if calls > 0 {
        calls.to_string()
    } else {
        String::new()
    };
    let warn = !inventory.failed_servers.is_empty();
    card(look, state, ChatCard::Connectors, count, warn, content)
}

/// One connector: its row, and its latest calls when it is open.
fn connector(
    look: &Look,
    state: &SessionState,
    entry: &ConnectorUse,
    mut content: Column<'static, Msg>,
) -> Column<'static, Msg> {
    let open = state.ui.open_connector.as_deref() == Some(entry.name.as_str());
    let mut row = ui::list_row(look, entry.name.clone())
        .meta(entry.calls.to_string())
        .dense(state.ui.compact)
        .on_press(Msg::InChat(InChatMsg::Connector(entry.name.clone())));
    if let Some(last) = entry.recent.last() {
        row = row.secondary(format!("{} · {}", last.tool, clock(last.at_ms)));
    }
    if entry.failed > 0 {
        row = row.trailing(
            ui::chip(look, Tone::Error, format!("{} failed", entry.failed)).size(ui::ChipSize::Sm),
        );
    }
    if state.ui.is_fresh(&format!("connector:{}", entry.name)) {
        row = row.trailing(live_dot(look));
    }
    row = row.trailing(ui::icon_ink(
        look,
        if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        },
        ui::tokens::ICON_SM,
        Ink::Text3,
    ));
    content = content.push(row);
    if !open {
        return content;
    }
    for call in entry.recent.iter().rev() {
        let mut row = ui::list_row(look, call.tool.clone())
            .light()
            .dense(state.ui.compact)
            .meta(clock(call.at_ms));
        if !call.summary.is_empty() {
            row = row.secondary(call.summary.clone());
        }
        if call.by_helper {
            row = row.trailing(ui::chip(look, Tone::Muted, "helper").size(ui::ChipSize::Sm));
        }
        if call.failed {
            row = row.trailing(ui::chip(look, Tone::Error, "failed").size(ui::ChipSize::Sm));
        }
        content = content.push(row);
    }
    let older = entry.calls.saturating_sub(entry.recent.len());
    if older > 0 {
        let line = format!("{older} older calls not kept");
        content = content.push(
            container(ui::tc(look, Role::Secondary, Ink::Text3, line))
                .padding([0.0, ui::tokens::SP3]),
        );
    }
    content
}

fn footer(look: &Look, failed: bool, mut content: Column<'static, Msg>) -> Column<'static, Msg> {
    if failed {
        content = content.push(empty(
            look,
            "Reconnect opens /mcp in this session, where you pick the server.",
        ));
    }
    let open = RowAction::Settings(SettingsSection::Mcp);
    content.push(
        container(
            ui::btn(look, ui::Kind::Ghost, "Manage servers")
                .size(ui::Size::Sm)
                .on_press(Msg::InChat(InChatMsg::Do(open))),
        )
        .padding([0.0, ui::tokens::SP1]),
    )
}
