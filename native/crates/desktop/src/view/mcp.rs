//! The MCP servers section of Settings: each agent's servers with their status, the switch, Edit, Reveal and Remove, and the
//! Remove question.

use super::stops::Stops;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::mcp_details::McpDetail;
use crate::mcp_service::{McpRow, McpSnapshot};
use crate::panel::McpState;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Severity, Tone, Verb};
use dawsha_mcp::{McpHealth, McpStatusReport, Server};
use iced::alignment::Vertical;
use iced::widget::{row, Column, Row, Space};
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
                let theme = app.settings.theme;
                body = body.push(agent_card(
                    state,
                    snapshot,
                    (agent, name),
                    theme,
                    &look,
                    stops,
                ));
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
    (agent, name): (&'static str, &'static str),
    theme: crate::settings::Theme,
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
        body = body.push(server_row(
            state,
            (snapshot, theme),
            item,
            writable,
            look,
            stops,
        ));
        if state.details.open.contains(&item.server.id) {
            body = body.push(super::mcp_details::details(
                state, item, writable, look, stops,
            ));
        }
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
    (snapshot, theme): (&McpSnapshot, crate::settings::Theme),
    item: &McpRow,
    writable: bool,
    look: &Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let server = &item.server;
    let (tone, text) = status_view(server, state.status.as_ref(), state.status_loading);
    let open = state.details.open.contains(&server.id);
    let toggle_details = Msg::McpDetail(McpDetail::Toggle(server.id.clone()));
    let mut row = ui::list_row(look, server.name.clone())
        .secondary(format!(
            "{} · {} · {}",
            server.scope, item.transport, item.line
        ))
        .on_press(toggle_details.clone())
        .trailing(ui::chip(look, tone, text))
        .trailing(on_in(snapshot, theme, &server.name, look));
    if server.toggle && writable {
        let (id, next) = (server.id.clone(), !server.enabled);
        let switch = ui::toggle(look, server.enabled, move |_| {
            Msg::ToggleMcp(id.clone(), next)
        });
        let press = Msg::ToggleMcp(server.id.clone(), next);
        row = row.trailing(stops.stop(look, switch, Some(press)));
    }
    let (icon, label) = if open {
        (ui::icons::CHEVRON_UP, "Hide details")
    } else {
        (ui::icons::CHEVRON_DOWN, "Details")
    };
    let button = ui::icon_btn(
        look,
        icon,
        label,
        ui::IconSize::Md,
        false,
        Some(toggle_details.clone()),
    );
    row.trailing(stops.stop(look, button, Some(toggle_details)))
        .into()
}

/// One mark per agent: lit where a server of this name is on in it.
fn on_in(
    snapshot: &McpSnapshot,
    theme: crate::settings::Theme,
    server: &str,
    look: &Look,
) -> Element<'static, Msg> {
    let mut marks = Row::new().spacing(2).align_y(Vertical::Center);
    for (agent, name) in AGENTS {
        let same = snapshot
            .rows
            .iter()
            .find(|row| row.server.agent == agent && row.server.name == server);
        let (mark, words) = match same {
            Some(row) if row.server.enabled => (
                super::home_marks::agent_mark(look, crate::pane::kind_of(agent), theme),
                format!("On in {name}"),
            ),
            found => (
                ui::t(look, Role::Secondary, "–").into(),
                match found {
                    Some(_) => format!("Off in {name}"),
                    None => format!("Not set up in {name}"),
                },
            ),
        };
        marks = marks.push(ui::tip_on(look, mark, words));
    }
    marks.into()
}

/// The status chip's tone and words, as Dawsha 1 shows them for each server.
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
