//! The Connectors section.

use super::{clock, section};
use crate::app::{Msg, SettingsSection};
use crate::panel::{ChatCard, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Ink, Lead, Look, Role, Tone};
use dawsha_agents::inventory::ConnectorUse;
use iced::widget::{column, container, Column};
use iced::Element;

/// How long "Sent /mcp" stands instead of the Reconnect button.
const SENT: std::time::Duration = std::time::Duration::from_secs(4);

pub(super) fn connectors_section(
    look: &Look,
    state: &SessionState,
    narrow: bool,
) -> Element<'static, Msg> {
    let inventory = &state.inventory;
    let mut content = Column::new().spacing(super::ROW_GAP);
    for entry in &inventory.connectors {
        content = connector(look, state, entry, content);
    }
    let sent = state.ui.mcp_sent.is_some_and(|at| at.elapsed() < SENT);
    for server in &inventory.failed_servers {
        let reconnect: Element<'static, Msg> = if sent {
            ui::tc(look, Role::Secondary, Ink::Text3, "Sent /mcp").into()
        } else if narrow {
            ui::icon_btn(
                look,
                icons::REFRESH,
                "Reconnect",
                ui::IconSize::Sm,
                false,
                Some(Msg::InChat(InChatMsg::Do(RowAction::Reconnect))),
            )
        } else {
            ui::btn(look, ui::Kind::Ghost, "Reconnect")
                .icon(icons::REFRESH)
                .size(ui::Size::Sm)
                .on_press(Msg::InChat(InChatMsg::Do(RowAction::Reconnect)))
                .into()
        };
        let row = ui::list_row(look, server.name.clone())
            .lead(Lead::Element(ui::inventory::status_dot(
                look,
                Ink::Needs,
                true,
            )))
            .plain(Ink::Text)
            .slim(state.ui.compact)
            .secondary("Not connected")
            .secondary_ink(Ink::Needs)
            .trailing(reconnect);
        content = content.push(row);
    }
    content = footer(look, !inventory.failed_servers.is_empty(), content);
    let calls: usize = inventory.connectors.iter().map(|entry| entry.calls).sum();
    let count = match calls {
        0 => String::new(),
        1 => "1 call".to_string(),
        calls => format!("{calls} calls"),
    };
    let warn = !inventory.failed_servers.is_empty();
    section(look, state, ChatCard::Connectors, count, warn, content)
}

/// One connector: its row, and its latest calls when it is open.
fn connector(
    look: &Look,
    state: &SessionState,
    entry: &ConnectorUse,
    mut content: Column<'static, Msg>,
) -> Column<'static, Msg> {
    let open = state.ui.open_connector.as_deref() == Some(entry.name.as_str());
    let moved = state.ui.moved(&format!("connector:{}", entry.name));
    let dot = match moved {
        Some((at, _)) => ui::live::ping(look, at),
        None => ui::inventory::status_dot(look, Ink::Done, false),
    };
    let mut row = ui::list_row(look, entry.name.clone())
        .lead(Lead::Element(dot))
        .meta(if entry.calls == 1 {
            "1 call".to_string()
        } else {
            format!("{} calls", entry.calls)
        })
        .plain(Ink::Text)
        .slim(state.ui.compact)
        .on_press(Msg::InChat(InChatMsg::Connector(entry.name.clone())));
    if let Some(last) = entry.recent.last() {
        row = row.secondary(format!("{} · {}", last.tool, clock(last.at_ms)));
    }
    if entry.failed > 0 {
        row = row.trailing(
            ui::chip(look, Tone::Error, format!("{} failed", entry.failed)).size(ui::ChipSize::Sm),
        );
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
    content = content.push(ui::live::arrived(look, row, moved));
    if !open {
        return content;
    }
    for call in entry.recent.iter().rev() {
        let mut row = ui::list_row(look, call.tool.clone())
            .plain(Ink::Text)
            .slim(state.ui.compact)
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
        content = content.push(super::quiet(
            look,
            "Reconnect opens /mcp in this session, where you pick the server.".to_string(),
        ));
    }
    content.push(manage(look))
}

fn manage<'a>(look: &Look) -> Element<'a, Msg> {
    let open = Msg::InChat(InChatMsg::Do(RowAction::Settings(SettingsSection::Mcp)));
    super::link_line(look, "Manage servers".to_string(), open)
}

/// What shows for the name in the "Nothing yet" line.
pub(super) fn nothing<'a>(look: &Look) -> Element<'a, Msg> {
    column![
        super::quiet(look, "No connectors used yet.".to_string()),
        manage(look)
    ]
    .spacing(ui::tokens::SP2)
    .into()
}
