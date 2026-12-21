//! Starting a session from a work item on the Delivery page: its worktree on the remote's default branch, and the agent that
//! opens with the item's prompt. The worktree is made off the window's thread; the agent starts when it is ready.

use iced::Task;
use std::time::SystemTime;

use super::worktree_flow::launch_in_worktree;
use super::{App, Msg};
use crate::delivery_start::{item_prompt, item_worktree};
use crate::worktree_launch::{short_id, started_text};
use crate::worktree_setup::{pending_path, store_at};
use dawsha_devops::model::ProviderKind;
use dawsha_workspace::{SessionWorktree, WorkItemTitle};

/// The launcher index of Claude, the agent a work item's session starts with.
pub const WORK_ITEM_LAUNCHER: usize = 1;

/// A work item's worktree, as the window receives it: the folder it belongs to, its prompt, and the worktree or the reason.
#[derive(Clone, Debug)]
pub struct ItemStart {
    /// The folder the work item's project lives in.
    pub folder: String,
    /// The prompt the agent opens with.
    pub prompt: String,
    /// The worktree, or the sentence for why it could not be made.
    pub result: Result<SessionWorktree, String>,
}

/// Starts a session for the work item at `index` of the Delivery list.
pub(super) fn start_item(app: &mut App, index: usize) -> Task<Msg> {
    let Some(source) = app.delivery.item_sources.get(index).cloned() else {
        return Task::none();
    };
    let item = &source.item;
    let prompt = item_prompt(item.id, &item.title, &item.description, &item.criteria);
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
                result,
            })
        },
    )
}

/// The worktree of a work item is made: the agent starts in it with the item's prompt.
pub(super) fn item_started(app: &mut App, start: ItemStart) -> Task<Msg> {
    match start.result {
        Ok(made) => {
            app.status = started_text(&made.branch);
            launch_in_worktree(
                app,
                WORK_ITEM_LAUNCHER,
                &start.folder,
                made.path,
                Some(start.prompt),
            );
        }
        Err(error) => app.status = error,
    }
    Task::none()
}
