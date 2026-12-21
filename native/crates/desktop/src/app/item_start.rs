//! Starting a session from a work item on the Delivery page after the user chooses its agent.

use iced::Task;
use std::time::SystemTime;

use super::worktree_flow::launch_in_worktree;
use super::{App, Msg};
use crate::delivery_start::{item_prompt, item_worktree};
use crate::delivery_ui::{item_launcher, ItemAgent, ItemAgentChoice};
use crate::worktree_launch::{short_id, started_text};
use crate::worktree_setup::{pending_path, store_at};
use dawsha_devops::model::ProviderKind;
use dawsha_workspace::{SessionWorktree, WorkItemTitle};

/// A work item's worktree, as the window receives it: folder, prompt, launcher and result.
#[derive(Clone, Debug)]
pub struct ItemStart {
    /// The folder the work item's project lives in.
    pub folder: String,
    /// The prompt the agent opens with.
    pub prompt: String,
    /// The selected agent launcher.
    pub launcher: usize,
    /// The worktree, or the sentence for why it could not be made.
    pub result: Result<SessionWorktree, String>,
}

/// Opens the agent choice for a work item in the Delivery list.
pub(super) fn start_item(app: &mut App, index: usize) -> Task<Msg> {
    let Some(source) = app.delivery.item_sources.get(index) else {
        return Task::none();
    };
    let item = &source.item;
    app.delivery.item_choice = Some(ItemAgentChoice {
        item_index: index,
        launcher: app.delivery.last_item_launcher,
        prompt: item_prompt(item.id, &item.title, &item.description, &item.criteria),
        title: format!("Start a session for #{} {}", item.id, item.title),
    });
    Task::none()
}

/// Starts creating a worktree once the user chooses an agent.
pub(super) fn choose_item_agent(app: &mut App, agent: ItemAgent) -> Task<Msg> {
    let Some(choice) = app.delivery.item_choice.take() else {
        return Task::none();
    };
    let launcher = item_launcher(agent);
    app.delivery.last_item_launcher = launcher;
    start_item_with_launcher(app, choice.item_index, launcher, choice.prompt)
}

fn start_item_with_launcher(
    app: &mut App,
    index: usize,
    launcher: usize,
    prompt: String,
) -> Task<Msg> {
    let Some(source) = app.delivery.item_sources.get(index).cloned() else {
        return Task::none();
    };
    let item = &source.item;
    let github = source.provider == Some(ProviderKind::Github);
    let short = short_id(SystemTime::now());
    let title = WorkItemTitle {
        id: item.id,
        title: item.title.clone(),
    };
    app.status = format!("Starting a session for #{}…", item.id);
    let folder = source.folder.clone();
    let folder_of_result = source.folder;
    Task::perform(
        async move {
            let mut store = store_at(pending_path());
            item_worktree(&mut store, &folder, github, title, &short)
        },
        move |result| {
            Msg::ItemStarted(ItemStart {
                folder: folder_of_result,
                prompt,
                launcher,
                result,
            })
        },
    )
}

/// Starts the chosen agent in the worktree once it has been made.
pub(super) fn item_started(app: &mut App, start: ItemStart) -> Task<Msg> {
    match start.result {
        Ok(made) => {
            app.status = started_text(&made.branch);
            launch_in_worktree(
                app,
                start.launcher,
                &start.folder,
                made.path,
                Some(start.prompt),
            );
        }
        Err(error) => app.status = error,
    }
    Task::none()
}
