//! Starting a session from a work item on the Delivery page after the user chooses its agent.

use iced::Task;
use std::time::SystemTime;

use super::worktree_flow::launch_in_worktree;
use super::{App, Msg};
use crate::delivery_load::{devops_remote_name, pull_request_worktree};
use crate::delivery_start::{item_prompt, item_worktree};
use crate::delivery_ui::{
    item_launcher, DeliveryItem, ItemAgent, ItemAgentChoice, PrAgentChoice, DEFAULT_ITEM_LAUNCHER,
};
use crate::worktree_launch::{short_id, started_text};
use crate::worktree_setup::{pending_path, store_at};
use dawsha_devops::model::ProviderKind;
use dawsha_workspace::PullRequestHead;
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
    let Some(source) = app.delivery.item_sources.get(index).cloned() else {
        return Task::none();
    };
    offer(app, source)
}

/// The launcher the dialog highlights: the project's default agent, and Codex when it has none.
pub(super) fn preferred_launcher(app: &App, folder: &str) -> usize {
    crate::app::sidebar::projects(app)
        .iter()
        .find(|project| {
            crate::recent::same(&project.folder, folder)
                && project.extra.contains_key("defaultAgent")
        })
        .map_or(DEFAULT_ITEM_LAUNCHER, |project| {
            crate::app::pages::default_agent(project).2
        })
}

/// Opens the agent choice for one work item.
pub(super) fn offer(app: &mut App, source: DeliveryItem) -> Task<Msg> {
    let launcher = preferred_launcher(app, &source.folder);
    let item = &source.item;
    app.delivery.item_choice = Some(ItemAgentChoice {
        launcher,
        prompt: item_prompt(item.id, &item.title, &item.description, &item.criteria),
        title: format!("Start a session for #{} {}", item.id, item.title),
        source,
    });
    Task::none()
}

/// Starts creating a worktree once the user chooses an agent.
pub(super) fn choose_item_agent(app: &mut App, agent: ItemAgent) -> Task<Msg> {
    let Some(choice) = app.delivery.item_choice.take() else {
        return Task::none();
    };
    let launcher = item_launcher(agent);
    start_item_with_launcher(app, choice.source, launcher, choice.prompt)
}

fn start_item_with_launcher(
    app: &mut App,
    source: DeliveryItem,
    launcher: usize,
    prompt: String,
) -> Task<Msg> {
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
    crate::work::perform(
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

/// Opens the agent choice for the pull request whose detail is on screen.
pub(super) fn start_pull_request(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_ref() else {
        return Task::none();
    };
    let Some(view) = pane.view.as_ref() else {
        return Task::none();
    };
    if let Some(at) = app.pr_session(&pane.folder, view.number) {
        let show = super::update(app, Msg::Sessions(crate::app::sessions::SessionsMsg::Show));
        return Task::batch([show, super::update(app, Msg::Focus(at))]);
    }
    let untrusted = [
        view.title.clone(),
        format!("Pull request: {}", view.url),
        view.description.clone(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n");
    let prompt = format!(
        "Work on pull request #{} ({} into {}). Read the change first, then wait for my instructions.\n\n{}",
        view.number,
        view.branch,
        view.target,
        crate::delivery_start::quoted_data(&untrusted)
    );
    let launcher = preferred_launcher(app, &pane.folder);
    app.delivery.pr_choice = Some(PrAgentChoice {
        folder: pane.folder.clone(),
        number: view.number,
        title: view.title.clone(),
        launcher,
        prompt,
        branch: view.branch.clone(),
        target: view.target.clone(),
        head_sha: view.head_sha.clone(),
        provider: pane.provider,
    });
    Task::none()
}

/// Starts a PR worktree once the user chooses an agent.
pub(super) fn choose_pr_agent(app: &mut App, agent: ItemAgent) -> Task<Msg> {
    let Some(choice) = app.delivery.pr_choice.take() else {
        return Task::none();
    };
    let launcher = item_launcher(agent);
    let short = short_id(SystemTime::now());
    let (user_data, folders) = super::delivery::read_inputs(app);
    let remote_folder = choice.folder.clone();
    let folder_for_result = choice.folder.clone();
    let prompt = choice.prompt;
    let number = choice.number;
    let branch = choice.branch;
    let head_sha = choice.head_sha;
    let github = choice.provider == Some(ProviderKind::Github);
    app.status = format!("Starting a session on PR #{number}…");
    crate::work::perform(
        async move {
            let remote = devops_remote_name(user_data.as_deref(), &folders, &remote_folder)?;
            let mut store = store_at(pending_path());
            pull_request_worktree(
                &mut store,
                &remote_folder,
                &remote,
                github,
                PullRequestHead {
                    id: number,
                    branch,
                    head_sha,
                },
                &short,
            )
        },
        move |result| {
            Msg::ItemStarted(ItemStart {
                folder: folder_for_result,
                prompt,
                launcher,
                result,
            })
        },
    )
}
