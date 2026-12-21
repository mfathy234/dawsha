//! The Delivery layout's messages: the pull requests and work items read when the layout opens, on Refresh and on a minute's
//! tick while a merge waits for its checks; the merge confirm; and the Clean up worktrees dialog. Each read and write runs off
//! the window's thread.

use std::time::{Duration, Instant};

use iced::Task;

use super::{App, Layout, Msg};
use crate::delivery_detail::{detail_view, DetailPane, DetailView};
use crate::delivery_load::{
    list_worktrees, load_delivery, load_pull_request, merge_pull_request, remove_worktrees,
    DeliveryLoad,
};
use crate::delivery_seen::{load_seen, save_seen, seen_path, unread_rows};
use crate::delivery_ui::{self as ui, Armed, DeliveryMsg as Dm};
use crate::recent;
use crate::worktrees_ui::{self as wt, CleanupAsk, CleanupState};
use dawsha_devops::model::PullRequestDetail;
use dawsha_workspace::{CleanupItem, CleanupList, CleanupOutcome};
use std::path::PathBuf;

/// How often the Delivery layout reads again while a merge waits for its checks.
const ARMED_EVERY: Duration = Duration::from_secs(60);
/// The sentence shown when no folder is chosen.
const NO_FOLDER: &str = "Choose a folder first.";

fn wrap(message: Dm) -> Msg {
    Msg::Delivery(message)
}

/// The Delivery layout opened: the pull requests and work items are read now.
pub(super) fn delivery_show(app: &mut App) -> Task<Msg> {
    refresh(app)
}

/// Reads again on the tick once a minute while a merge is armed and the layout shows.
pub(super) fn delivery_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let due = app.layout == Layout::Delivery
        && app.delivery.armed.is_some()
        && app
            .delivery
            .read_at
            .is_none_or(|at| now.saturating_duration_since(at) >= ARMED_EVERY);
    if due {
        return refresh(app);
    }
    Task::none()
}

/// The data folder and recent folders the reads use.
fn read_inputs(app: &App) -> (Option<PathBuf>, Vec<String>) {
    let user_data = app
        .locations
        .accounts
        .as_ref()
        .map(|locations| locations.user_data.clone());
    (user_data, app.settings.recent_folders.clone())
}

fn refresh(app: &mut App) -> Task<Msg> {
    if app.delivery.loading {
        return Task::none();
    }
    app.delivery.loading = true;
    let (user_data, folders) = read_inputs(app);
    Task::perform(
        async move { load_delivery(user_data.as_deref(), &folders) },
        |load| wrap(Dm::Loaded(load)),
    )
}

fn loaded(app: &mut App, load: DeliveryLoad) -> Task<Msg> {
    let rows = unread_rows(ui::pr_rows(&load.prs), &load_seen(&seen_path()));
    let state = &mut app.delivery;
    state.loading = false;
    state.read_at = Some(Instant::now());
    let closed = state
        .armed
        .as_ref()
        .filter(|armed| load.error.is_none() && !ui::armed_still_open(armed, &rows))
        .map(|armed| armed.number);
    if let Some(number) = closed {
        state.armed = None;
        state.notice = Some(format!(
            "PR #{number} is no longer open, so its merge was cancelled."
        ));
    }
    state.prs = rows;
    state.items = ui::item_rows(&load.items);
    state.item_sources = load.items.clone();
    state.error = load.error;
    armed_check(app)
}

/// Merges the armed pull request once its checks passed on the commit the user agreed to. It runs once.
fn armed_check(app: &mut App) -> Task<Msg> {
    let due = app
        .delivery
        .armed
        .as_ref()
        .is_some_and(|armed| ui::armed_is_due(armed, &app.delivery.prs));
    if !due || app.delivery.merging {
        return Task::none();
    }
    let Some(armed) = app.delivery.armed.take() else {
        return Task::none();
    };
    app.delivery.merging = true;
    app.delivery.notice = Some(format!("Merging PR #{}…", armed.number));
    Task::perform(
        async move { merge_pull_request(&armed.folder, armed.number, &armed.head_sha) },
        |result| wrap(Dm::Merged(result)),
    )
}

fn ask_merge(app: &mut App, index: usize) {
    app.delivery.ask = app.delivery.prs.get(index).and_then(ui::merge_ask);
}

fn confirm_merge(app: &mut App) -> Task<Msg> {
    let Some(ask) = app.delivery.ask.take() else {
        return Task::none();
    };
    app.delivery.armed = Some(Armed {
        folder: ask.folder,
        number: ask.number,
        title: ask.title,
        head_sha: ask.head_sha,
    });
    app.delivery.notice = None;
    armed_check(app)
}

fn merged(app: &mut App, result: Result<String, String>) {
    app.delivery.merging = false;
    app.delivery.notice = Some(match result {
        Ok(message) => message,
        Err(error) => error,
    });
}

/// The worktrees of the chosen folder that a running session does not use, as the cleanup dialog needs them.
fn open_paths(app: &App) -> Vec<String> {
    app.panes
        .iter()
        .filter(|pane| pane.exit.is_none())
        .filter_map(|pane| pane.launch.as_ref().map(|launch| launch.cwd.clone()))
        .collect()
}

fn chosen_folder(app: &mut App) -> Option<String> {
    let folder = app.settings.folder.clone();
    if folder.is_none() {
        app.delivery.notice = Some(NO_FOLDER.to_string());
    }
    folder
}

fn open_cleanup(app: &mut App) -> Task<Msg> {
    let Some(folder) = chosen_folder(app) else {
        return Task::none();
    };
    let open = open_paths(app);
    Task::perform(
        async move { list_worktrees(&folder, &open, false) },
        |result| wrap(Dm::CleanupListed(result)),
    )
}

fn cleanup_listed(app: &mut App, result: Result<CleanupList, String>) {
    match result {
        Err(error) => app.delivery.notice = Some(error),
        Ok(list) if list.candidates.is_empty() => {
            let project = app
                .settings
                .folder
                .as_deref()
                .map(recent::label)
                .unwrap_or_default();
            app.delivery.notice = Some(wt::empty_text(&project));
        }
        Ok(list) => {
            let folder = app.settings.folder.clone().unwrap_or_default();
            let project = recent::label(&folder);
            app.delivery.cleanup = Some(CleanupState::new(&project, &folder, &list));
        }
    }
}

fn refresh_cleanup(app: &mut App) -> Task<Msg> {
    let open = open_paths(app);
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return Task::none();
    };
    if state.busy {
        return Task::none();
    }
    state.status = "Fetching from the remote...".to_string();
    let folder = state.folder.clone();
    Task::perform(
        async move { list_worktrees(&folder, &open, true) },
        |result| wrap(Dm::CleanupRefreshed(result)),
    )
}

fn cleanup_refreshed(app: &mut App, result: Result<CleanupList, String>) {
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return;
    };
    match result {
        Ok(list) => state.refreshed(&list),
        Err(error) => state.status = error,
    }
}

fn update_cleanup(app: &mut App, change: impl FnOnce(&mut CleanupState)) {
    if let Some(state) = app.delivery.cleanup.as_mut() {
        change(state);
    }
}

fn ask_removal(app: &mut App) {
    if let Some(state) = app.delivery.cleanup.as_mut() {
        let plan = state.plan();
        if !plan.items.is_empty() {
            state.ask = Some(CleanupAsk::Removal(plan));
        }
    }
}

/// The first confirm passed: when some worktree may lose work, the extra confirm asks next; otherwise the removal runs.
fn confirm_removal(app: &mut App) -> Task<Msg> {
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return Task::none();
    };
    let Some(CleanupAsk::Removal(plan)) = state.ask.clone() else {
        return Task::none();
    };
    if wt::risks_copy(&plan).is_some() {
        state.ask = Some(CleanupAsk::Risks(plan));
        return Task::none();
    }
    run_removal(app, plan.items)
}

fn confirm_risks(app: &mut App) -> Task<Msg> {
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return Task::none();
    };
    let Some(CleanupAsk::Risks(plan)) = state.ask.clone() else {
        return Task::none();
    };
    run_removal(app, plan.items)
}

fn run_removal(app: &mut App, items: Vec<CleanupItem>) -> Task<Msg> {
    let open = open_paths(app);
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return Task::none();
    };
    state.ask = None;
    state.busy = true;
    state.status = "Removing…".to_string();
    let folder = state.folder.clone();
    Task::perform(
        async move { remove_worktrees(&folder, &open, items) },
        |result| wrap(Dm::CleanupRemoved(result)),
    )
}

fn removed(app: &mut App, result: Result<CleanupOutcome, String>) {
    match result {
        Ok(outcome) => {
            let kept: Vec<String> = outcome
                .failed
                .iter()
                .map(|failure| failure.error.clone())
                .collect();
            app.delivery.notice = Some(wt::result_summary(
                outcome.removed.len(),
                outcome.branches_deleted.len(),
                &kept,
            ));
            app.delivery.cleanup = None;
            app.delivery.read_at = None;
        }
        Err(error) => {
            update_cleanup(app, |state| {
                state.busy = false;
                state.status = error;
            });
        }
    }
}

fn close_cleanup(app: &mut App) {
    if app
        .delivery
        .cleanup
        .as_ref()
        .is_some_and(|state| !state.busy)
    {
        app.delivery.cleanup = None;
    }
}

/// Handles one Delivery message.
pub(super) fn delivery_update(app: &mut App, message: Dm) -> Task<Msg> {
    match message {
        Dm::Refresh => return refresh(app),
        Dm::Loaded(load) => return loaded(app, load),
        Dm::AskMerge(index) => ask_merge(app, index),
        Dm::ConfirmMerge => return confirm_merge(app),
        Dm::DisarmMerge => app.delivery.armed = None,
        Dm::CancelAsk => {
            app.delivery.ask = None;
            update_cleanup(app, |state| state.ask = None);
        }
        Dm::Merged(result) => {
            merged(app, result);
            return refresh(app);
        }
        Dm::OpenCleanup => return open_cleanup(app),
        Dm::CleanupListed(result) => cleanup_listed(app, result),
        Dm::CleanupRefresh => return refresh_cleanup(app),
        Dm::CleanupRefreshed(result) => cleanup_refreshed(app, result),
        Dm::CleanupTick { path, on } => update_cleanup(app, |state| state.toggle(&path, on)),
        Dm::CleanupFilter(filter) => update_cleanup(app, |state| state.filter = filter),
        Dm::CleanupAll(on) => update_cleanup(app, |state| state.toggle_shown(on)),
        Dm::CleanupBranches(on) => update_cleanup(app, |state| state.delete_branches = on),
        Dm::CleanupPressed => ask_removal(app),
        Dm::CleanupConfirm => return confirm_removal(app),
        Dm::CleanupConfirmRisks => return confirm_risks(app),
        Dm::CleanupRemoved(result) => removed(app, result),
        Dm::CloseCleanup => close_cleanup(app),
        Dm::StartItem(index) => return super::item_start::start_item(app, index),
        Dm::ChooseItemAgent(agent) => return super::item_start::choose_item_agent(app, agent),
        Dm::CancelItemAgent => app.delivery.item_choice = None,
        Dm::OpenDetail(index) => return open_detail(app, index),
        Dm::DetailRead(result) => detail_read(app, result),
        Dm::CloseDetail => app.delivery.detail = None,
    }
    Task::none()
}

fn open_detail(app: &mut App, index: usize) -> Task<Msg> {
    let Some(row) = app.delivery.prs.get(index).cloned() else {
        return Task::none();
    };
    app.delivery.detail = Some(DetailPane::loading(&row.folder, row.number, row.provider));
    let (user_data, folders) = read_inputs(app);
    let folder = row.folder;
    let number = row.number;
    Task::perform(
        async move { load_pull_request(user_data.as_deref(), &folders, &folder, number).map(Box::new) },
        |result| wrap(Dm::DetailRead(result)),
    )
}

fn detail_read(app: &mut App, result: Result<Box<PullRequestDetail>, String>) {
    match result {
        Ok(detail) => {
            let provider = app.delivery.detail.as_ref().and_then(|pane| pane.provider);
            let view = detail_view(&detail, provider);
            mark_reviewed(app, &view);
            update_detail(app, |pane| {
                pane.view = Some(view);
                pane.error = None;
            });
        }
        Err(error) => update_detail(app, |pane| pane.error = Some(error)),
    }
}

fn update_detail(app: &mut App, change: impl FnOnce(&mut DetailPane)) {
    if let Some(pane) = app.delivery.detail.as_mut() {
        change(pane);
    }
}

/// Records the pull request's comments as read, as Electron does when its review view shows, and clears the row's count.
fn mark_reviewed(app: &mut App, view: &DetailView) {
    let path = seen_path();
    let mut seen = load_seen(&path);
    seen.mark_read(&view.url, view.new_comments);
    if let Err(error) = save_seen(&path, &seen) {
        app.delivery.notice = Some(format!(
            "Could not save the comments you have read: {error}"
        ));
    }
    for row in app
        .delivery
        .prs
        .iter_mut()
        .filter(|row| row.url == view.url)
    {
        row.new_comments = 0;
    }
}
