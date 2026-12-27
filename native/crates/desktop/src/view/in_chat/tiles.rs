//! The numbers at the top of In this chat: one tile per card, which jumps to it.

use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg};
use crate::ui::inventory::Stat;
use crate::ui::{self, Look};
use iced::Element;

pub(super) fn tiles(
    app: &App,
    look: &Look,
    running: usize,
    across: usize,
) -> Element<'static, Msg> {
    let stats = app
        .settings
        .sessions
        .chat_order
        .iter()
        .map(|kind| {
            (
                stat(app, *kind, running, across > 2),
                Msg::InChat(InChatMsg::GoTo(*kind)),
            )
        })
        .collect();
    ui::inventory::stat_grid(look, stats, across)
}

/// `short` when three or more tiles share a line, where the long label would be cut.
fn stat(app: &App, kind: ChatCard, running: usize, short: bool) -> Stat {
    let inventory = &app.panel.session.inventory;
    let done = inventory
        .plan
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let active = inventory
        .plan
        .iter()
        .filter(|step| step.status == "in_progress")
        .count();
    let calls: usize = inventory.connectors.iter().map(|entry| entry.calls).sum();
    // The agent's own list counts when the log gives no plan.
    let (done, steps) = match app.chat.todo.as_ref() {
        Some(todo) if inventory.plan.is_empty() => (todo.done, todo.total),
        _ => (done, inventory.plan.len()),
    };
    let (count, label) = match kind {
        ChatCard::Todo => (steps, "done"),
        ChatCard::Connectors => (calls, "calls"),
        ChatCard::Files => (inventory.files.len(), "files"),
        ChatCard::Commands => (inventory.commands.count, "commands"),
        ChatCard::Skills => (inventory.skills.len(), "skills"),
        ChatCard::Artifacts => (inventory.artifacts.len(), "artifacts"),
        ChatCard::Pulls => (
            inventory.pulls.len(),
            if short { "PRs" } else { "pull requests" },
        ),
        ChatCard::Helpers => (running, "running"),
        ChatCard::Ports => (super::ports::session_ports(app).len(), "ports"),
    };
    let not_counted = matches!(kind, ChatCard::Todo | ChatCard::Helpers);
    let label = match label.strip_suffix('s') {
        Some(single) if count == 1 && !not_counted => single,
        _ => label,
    };
    let value = match kind {
        ChatCard::Todo if count == 0 => "-".to_string(),
        ChatCard::Todo => format!("{done}/{count}"),
        _ => count.to_string(),
    };
    let (_, icon, ink) = super::section(kind);
    Stat {
        icon,
        ink,
        value,
        label,
        empty: count == 0,
        pill: (kind == ChatCard::Todo && active > 0).then(|| {
            let state = app
                .panes
                .get(app.focused)
                .map(crate::app::sidebar::pane_state);
            crate::todo_truth::active_words(active, state)
        }),
        animate: app.panel.session.ui.moving(),
    }
}
