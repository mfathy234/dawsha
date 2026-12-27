//! The inbox of the Orchestrator's page: ticking, clearing and planning what was picked.

use super::{App, Msg};
use crate::inbox_items::{InboxMsg, Source};
use iced::Task;

/// Whether the page collects from `source`.
pub fn source_on(_app: &App, _source: Source) -> bool {
    true
}

pub fn update(app: &mut App, message: InboxMsg) -> Task<Msg> {
    match message {
        InboxMsg::Pick(key) => {
            if !app.inbox.picked.remove(&key) {
                app.inbox.picked.insert(key);
            }
        }
        InboxMsg::Clear => app.inbox.picked.clear(),
        InboxMsg::Plan => plan(app),
        InboxMsg::Remove(key) => {
            app.inbox.picked.remove(&key);
            app.inbox.items.retain(|item| item.key != key);
        }
        InboxMsg::Source(..) | InboxMsg::Refresh => {}
    }
    Task::none()
}

/// Opens the start dialog with the picked items of the first picked project as the goal.
fn plan(app: &mut App) {
    let Some((project, _)) = app.inbox.per_project().into_iter().next() else {
        return;
    };
    let goal: String = app
        .inbox
        .items
        .iter()
        .filter(|item| item.project == project && app.inbox.picked.contains(&item.key))
        .map(|item| format!("- {}\n", crate::orch::words::cut(&item.title, 160)))
        .collect();
    super::factory::open_setup(app, &project, goal.trim_end());
}
