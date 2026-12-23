//! The MCP servers section of Settings: each agent's servers with their status, the switch, Edit, Reveal and Remove, and the
//! Remove question.

use super::stops::Stops;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::mcp_service::{McpRow, McpSnapshot};
use crate::panel::McpState;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Severity, Tone, Verb};
use dawsha_mcp::{McpHealth, McpStatusReport, Server};
use iced::widget::{row, Column, Space};
use iced::{Element, Length};

/// The agents in the order the section lists them, with the name each card carries.
const AGENTS: [(&str, &str); 2] = [("claude", "Claude Code"), ("codex", "Codex")];

/// The body of the MCP servers section.
pub(super) fn mcp_body<'a>(app: &'a App, p: Palette, stops: &Stops) -> Element<'a, Msg> {
    let look = Look::new(p);
    let state = &app.panel.mcp;
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &state.error {
        body = body.push(ui::callout(&look, Severity::Error, error.clone(), None));
    }
    body = body
        .push(toolbar(state, &look, stops))
        .push(search_box(state, &look, stops));
    match &state.snapshot {
        None if state.busy => body.push(ui::loading(&look, "Reading the MCP files of your agents")),
        None => body,
        Some(snapshot) => {
            for (agent, name) in AGENTS {
                body = body.push(agent_card(state, snapshot, agent, name, &look, stops));
            }
            body
        }
    }
    .into()
}

const FILTER_FIELD: &str = "mcp-filter";

fn toolbar(state: &McpState, look: &Look, stops: &Stops) -> Element<'static, Msg> {
    let refresh = (!state.busy).then_some(Msg::ReadMcp);
    let add = (!state.busy).then_some(Msg::OpenAddMcp);
    row![
        stops.stop(
            look,
            ui::btn(look, Kind::Default, "Refresh").on_press_maybe(refresh.clone()),
            refresh,
        ),
        Space::new().width(Length::Fill),
        stops.stop(
            look,
            ui::btn(look, Kind::Primary, "Add server").on_press_maybe(add.clone()),
            add,
        ),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn search_box(state: &McpState, look: &Look, stops: &Stops) -> Element<'static, Msg> {
    let field = ui::field(look, "Filter servers", state.query.clone())
        .id(iced::widget::Id::new(FILTER_FIELD))
        .search()
        .on_input(Msg::SearchMcp);
    stops.stop(
        look,
        field,
        Some(Msg::SettingsScreen(SettingsMsg::FocusId(FILTER_FIELD))),
    )
}

fn agent_card(
    state: &McpState,
    snapshot: &McpSnapshot,
    agent: &'static str,
    name: &'static str,
    look: &Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let writable = if agent == "codex" {
        snapshot.codex_writable
    } else {
        snapshot.claude_writable
    };
    let rows: Vec<&McpRow> = snapshot
        .rows
        .iter()
        .filter(|row| row.server.agent == agent)
        .filter(|row| matches(&row.server, &state.query))
        .collect();
    let total = snapshot
        .rows
        .iter()
        .filter(|row| row.server.agent == agent)
        .count();
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if !writable {
        body = body.push(ui::callout(
            look,
            Severity::Error,
            format!("Dawsha cannot write this file. It is read-only, or another program has it open. Switches and edits are paused for {name}."),
            None,
        ));
    }
    if total == 0 {
        body = body.push(ui::empty_line(
            look,
            format!("No MCP servers for {name} yet. Add one here."),
        ));
    }
    for item in rows {
        body = body.push(server_row(state, item, writable, look, stops));
    }
    let trailing = vec![
        ui::chip(look, Tone::Neutral, count_label(total)).into(),
        stops.stop(
            look,
            ui::btn(look, Kind::Ghost, "Add")
                .on_press_maybe((writable && !state.busy).then_some(Msg::OpenAddMcp)),
            (writable && !state.busy).then_some(Msg::OpenAddMcp),
        ),
    ];
    ui::card_headed(look, name, trailing, body).into()
}

fn count_label(total: usize) -> String {
    match total {
        1 => "1 server".into(),
        n => format!("{n} servers"),
    }
}

fn matches(server: &Server, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || format!("{} {}", server.name, server.scope)
            .to_lowercase()
            .contains(&query)
}

fn server_row(
    state: &McpState,
    item: &McpRow,
    writable: bool,
    look: &Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let server = &item.server;
    let (tone, text) = status_view(server, state.status.as_ref(), state.status_loading);
    let mut row = ui::list_row(look, server.name.clone())
        .secondary(format!("{} · {}", server.scope, item.transport))
        .meta(item.line.clone())
        .trailing(ui::chip(look, tone, text));
    if server.toggle && writable {
        let (id, next) = (server.id.clone(), !server.enabled);
        let switch = ui::toggle(look, server.enabled, move |_| {
            Msg::ToggleMcp(id.clone(), next)
        });
        let press = Msg::ToggleMcp(server.id.clone(), next);
        row = row.trailing(stops.stop(look, switch, Some(press)));
    } else if !server.toggle {
        row = row.trailing(ui::t(look, Role::Secondary, "Edit to switch"));
    }
    let free = !state.busy;
    let actions = [
        (
            Kind::Ghost,
            "Edit",
            (writable && free).then_some(Msg::EditMcp(server.id.clone())),
        ),
        (
            Kind::Ghost,
            "Reveal",
            free.then_some(Msg::RevealMcp(server.id.clone())),
        ),
        (
            Kind::Ghost,
            "Open config",
            free.then_some(Msg::OpenMcpConfig(server.id.clone())),
        ),
        (
            Kind::DangerQuiet,
            "Remove",
            (writable && free).then_some(Msg::AskRemoveMcp(server.id.clone())),
        ),
    ];
    for (kind, label, press) in actions {
        let button = ui::btn(look, kind, label).on_press_maybe(press.clone());
        row = row.trailing(stops.stop(look, button, press));
    }
    row.into()
}

/// The status chip's tone and words, as Electron shows them for each server.
pub(super) fn status_view(
    server: &Server,
    status: Option<&McpStatusReport>,
    checking: bool,
) -> (Tone, &'static str) {
    if !server.enabled {
        return (Tone::Muted, "Off");
    }
    if server.agent != "claude" {
        return (Tone::Muted, "Not checked");
    }
    match status.and_then(|report| report.by_id.get(&server.id)) {
        Some(found) => match found.health {
            McpHealth::Connected => (Tone::Done, "Connected"),
            McpHealth::Auth => (Tone::Needs, "Needs sign-in"),
            McpHealth::Failed => (Tone::Error, "Not connected"),
            McpHealth::Skipped => (Tone::Muted, "Not checked: folder not trusted"),
        },
        None if checking => (Tone::Muted, "Checking…"),
        None => (Tone::Muted, "Not checked"),
    }
}

/// The Remove question for one server, drawn over the window while it is open.
pub(super) fn remove_dialog<'a>(state: &McpState, p: Palette) -> Option<Element<'a, Msg>> {
    let remove = state.confirm_remove.as_ref()?;
    let look = Look::new(p);
    let consequence = format!(
        "comes out of {}. Sessions that are already running keep it until they restart. Dawsha saves a copy of the file first.",
        remove.place
    );
    Some(ui::dialog_layer(
        &look,
        ui::confirm(
            &look,
            Verb::Remove,
            "MCP server",
            &remove.name,
            &consequence,
            Msg::ConfirmRemoveMcp,
            Msg::CancelRemoveMcp,
        ),
    ))
}
