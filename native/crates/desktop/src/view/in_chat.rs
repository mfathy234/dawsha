//! The In this chat tab: what the focused session planned, used and started, one foldable card per kind.

pub(super) mod extra;
mod files;
mod helpers;
mod lists;

use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg, SessionState};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Lead, Look, Role, Tone};
use dawsha_agents::inventory::ConnectorUse;
use iced::widget::{column, row, Column};
use iced::{Alignment, Element, Length};

/// The body of the In this chat tab.
pub(in crate::view) fn in_chat_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.session;
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(note) = note(app) {
        body = body.push(ui::empty_line(&look, note));
    }
    for error in [&state.inventory_error, &state.workers_error]
        .into_iter()
        .flatten()
    {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    if !supported(app) {
        return body.into();
    }
    let todo = app.chat.todo.as_ref();
    let folder = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map_or("", |launch| launch.cwd.as_str());
    let helpers = helpers::helpers(state);
    body = body.push(tiles(&look, state, helpers.running));
    let mut helpers = Some(helpers);
    for kind in &app.settings.sessions.chat_order {
        let next = match kind {
            ChatCard::Todo => Some(todo_card(&look, state, todo)),
            ChatCard::Connectors => Some(connectors_card(&look, state)),
            ChatCard::Files => Some(files::files_card(&look, state, folder)),
            ChatCard::Commands => Some(extra::commands_card(&look, state)),
            ChatCard::Skills => Some(lists::skills_card(&look, state)),
            ChatCard::Artifacts => Some(lists::artifacts_card(&look, state)),
            ChatCard::Pulls => Some(lists::pulls_card(&look, state)),
            ChatCard::Helpers => helpers
                .take()
                .map(|found| helpers::helpers_card(&look, state, found)),
            ChatCard::Ports => Some(extra::ports_card(app, &look)),
        };
        if let Some(next) = next {
            body = body.push(next);
        }
    }
    body = body.push(
        ui::btn(&look, ui::Kind::Default, "Continue in a new session")
            .size(ui::Size::Sm)
            .on_press(Msg::InChat(InChatMsg::Continue)),
    );
    body.into()
}

fn supported(app: &App) -> bool {
    app.panes.get(app.focused).is_some_and(|pane| {
        matches!(
            pane.kind,
            crate::pane::Kind::Claude | crate::pane::Kind::Codex
        )
    })
}

/// Why the cards are empty, when there is a reason to give.
fn note(app: &App) -> Option<String> {
    let state = &app.panel.session;
    let pane = app.panes.get(app.focused)?;
    let text = match pane.kind {
        crate::pane::Kind::Shell => "Not available for a shell yet.".to_string(),
        crate::pane::Kind::Antigravity => "Not available for Antigravity yet.".to_string(),
        _ if pane.agent_session.is_none() => {
            "Waiting for the session to start. It fills in after your first message.".to_string()
        }
        _ if state.inventory_loaded_at.is_none() => "Reading the session log…".to_string(),
        _ if !state.inventory.log_found => {
            "No session log yet. It appears after your first message.".to_string()
        }
        _ => return None,
    };
    Some(text)
}

/// One foldable card: its icon and title, a count, and its content.
fn card(
    look: &Look,
    state: &SessionState,
    kind: ChatCard,
    count: String,
    warn: bool,
    content: Column<'static, Msg>,
) -> Element<'static, Msg> {
    let (title, icon) = match kind {
        ChatCard::Todo => ("To-do", icons::TOOL_TODO),
        ChatCard::Connectors => ("Connectors", icons::PLUG),
        ChatCard::Files => ("Files", icons::FILE),
        ChatCard::Skills => ("Skills", icons::NAV_SKILLS),
        ChatCard::Artifacts => ("Artifacts", icons::LAYOUT),
        ChatCard::Pulls => ("Pull requests", icons::PR_OPEN),
        ChatCard::Helpers => ("Helpers", icons::TOOL_AGENT),
        ChatCard::Commands => ("Commands", icons::TERMINAL),
        ChatCard::Ports => ("Dev ports", icons::PLUG),
    };
    let folded = state.ui.folded.contains(&kind);
    let mut head = ui::list_row(look, title)
        .lead(Lead::Icon(icon))
        .on_press(Msg::InChat(InChatMsg::Fold(kind)));
    if warn && folded {
        head = head.trailing(ui::icon_ink(
            look,
            icons::CIRCLE_ALERT,
            ui::tokens::ICON_SM,
            Ink::Needs,
        ));
    }
    if !count.is_empty() {
        head = head.trailing(ui::counter(look, Tone::Neutral, count));
    }
    head = head.trailing(ui::icon_btn(
        look,
        icons::MORE,
        "Move this card",
        ui::IconSize::Sm,
        false,
        Some(Msg::InChat(InChatMsg::CardMenu(kind))),
    ));
    head = head.trailing(ui::icon_ink(
        look,
        if folded {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        },
        ui::tokens::ICON_SM,
        Ink::Text3,
    ));
    let mut body = column![head].spacing(ui::tokens::SP1);
    if !folded {
        body = body.push(content);
    }
    ui::card(look, body)
        .padding(ui::tokens::SP2)
        .width(Length::Fill)
        .into()
}

/// The dot on a row the agent has just touched.
fn live_dot(look: &Look) -> Element<'static, Msg> {
    ui::icon_sized(icons::CIRCLE, ui::tokens::SP2, look.accent_ink)
}

/// A card's sentence when it has nothing to list.
fn empty(look: &Look, sentence: &'static str) -> Element<'static, Msg> {
    iced::widget::container(ui::empty_line(look, sentence))
        .padding([ui::tokens::SP1, ui::tokens::SP3])
        .into()
}

/// The numbers at a glance.
fn tiles(look: &Look, state: &SessionState, running: usize) -> Element<'static, Msg> {
    let inventory = &state.inventory;
    let done = inventory
        .plan
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let calls: usize = inventory.connectors.iter().map(|entry| entry.calls).sum();
    let todo = if inventory.plan.is_empty() {
        "-".to_string()
    } else {
        format!("{done}/{}", inventory.plan.len())
    };
    let values = [
        (todo, "done", inventory.plan.is_empty()),
        (calls.to_string(), "calls", calls == 0),
        number(inventory.files.len(), "files"),
        number(inventory.skills.len(), "skills"),
        number(inventory.artifacts.len(), "artifacts"),
        number(inventory.pulls.len(), "pull requests"),
        number(running, "running"),
    ];
    let mut grid = Column::new().spacing(ui::tokens::SP2);
    for line in values.chunks(4) {
        let mut cells = row![].spacing(ui::tokens::SP2);
        for (value, label, muted) in line {
            let ink = if *muted { Ink::Text3 } else { Ink::Text };
            cells = cells.push(
                column![
                    ui::tc(look, Role::DialogTitle, ink, value.clone()),
                    ui::tc(look, Role::Caption, Ink::Text3, *label)
                ]
                .align_x(Alignment::Center)
                .width(Length::Fill),
            );
        }
        for _ in line.len()..4 {
            cells = cells.push(iced::widget::space().width(Length::Fill));
        }
        grid = grid.push(cells);
    }
    ui::card(look, grid)
        .padding(ui::tokens::SP3)
        .width(Length::Fill)
        .into()
}

fn number(count: usize, label: &'static str) -> (String, &'static str, bool) {
    (count.to_string(), label, count == 0)
}

fn todo_card(
    look: &Look,
    state: &SessionState,
    chat: Option<&dawsha_chat::todo::Progress>,
) -> Element<'static, Msg> {
    let plan = &state.inventory.plan;
    let done = plan
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let mut content = Column::new().spacing(ui::tokens::SP1);
    let count = if plan.is_empty() {
        content = match chat {
            Some(todo) => content.push(
                ui::list_row(look, todo.current.clone())
                    .meta(format!("{} of {}", todo.done, todo.total)),
            ),
            None => content.push(empty(
                look,
                "No to-do list yet. The agent writes one for jobs with a few steps.",
            )),
        };
        String::new()
    } else {
        let part = u16::try_from(done).unwrap_or(u16::MAX);
        let whole = u16::try_from(plan.len()).unwrap_or(u16::MAX);
        content = content.push(
            iced::widget::container(ui::bar(
                look,
                Some(f32::from(part) / f32::from(whole.max(1))),
                ui::BarSize::Sm,
                ui::Level::Normal,
                false,
            ))
            .padding([ui::tokens::SP1, ui::tokens::SP3]),
        );
        for step in plan {
            let (mark, muted) = match step.status.as_str() {
                "completed" => (
                    ui::icon_ink(look, icons::CIRCLE_CHECK, ui::tokens::ICON_MD, Ink::Accent),
                    true,
                ),
                "in_progress" => (ui::spinner::spinner(look), false),
                _ => (
                    ui::icon_ink(look, icons::CIRCLE, ui::tokens::ICON_MD, Ink::Text3),
                    false,
                ),
            };
            let ink = if muted { Ink::Text3 } else { Ink::Text };
            content = content.push(
                iced::widget::container(
                    row![
                        mark,
                        ui::tc(look, Role::Body, ink, step.label.clone()).width(Length::Fill)
                    ]
                    .spacing(ui::tokens::SP2),
                )
                .padding([ui::tokens::SP1, ui::tokens::SP3]),
            );
        }
        format!("{done} of {}", plan.len())
    };
    card(look, state, ChatCard::Todo, count, false, content)
}

fn connectors_card(look: &Look, state: &SessionState) -> Element<'static, Msg> {
    let inventory = &state.inventory;
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if inventory.connectors.is_empty() && inventory.failed_servers.is_empty() {
        content = content.push(empty(look, "No connectors used yet."));
    }
    for entry in &inventory.connectors {
        content = connector(look, state, entry, content);
    }
    for server in &inventory.failed_servers {
        let mut row = ui::list_row(look, server.name.clone())
            .lead(Lead::Icon(icons::LINK_DROPPED))
            .trailing(ui::chip(look, Tone::Needs, "Not connected").size(ui::ChipSize::Sm));
        if !server.error.is_empty() {
            row = row.secondary(server.error.clone());
        }
        content = content.push(row);
    }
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
            iced::widget::container(ui::tc(look, Role::Secondary, Ink::Text3, line))
                .padding([0.0, ui::tokens::SP3]),
        );
    }
    content
}

/// The local time of day, or nothing for a record without one.
fn clock(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .filter(|_| at_ms > 0)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
