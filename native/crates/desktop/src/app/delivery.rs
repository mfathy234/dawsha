//! The Delivery layout's messages: the pull requests and work items read when the layout opens, on Refresh and on a minute's
//! tick while a merge waits for its checks; the merge confirm; and the Clean up worktrees dialog. Each read and write runs off
//! the window's thread.

use std::time::{Duration, Instant};

use iced::Task;

use super::{delivery_review, delivery_review_read, App, Layout, Msg};
use crate::delivery_load::{
    create_pull_request, list_worktrees, load_delivery, merge_pull_request, pull_request_overview,
    remove_worktrees, DeliveryLoad,
};
use crate::delivery_seen::{load_seen, seen_path, unread_rows};
use crate::delivery_ui::{self as ui, Armed, DeliveryMsg as Dm};
use crate::recent;
use crate::worktrees_ui::{self as wt, CleanupAsk, CleanupState};
use dawsha_workspace::{CleanupItem, CleanupList, CleanupOutcome};
use std::collections::HashMap;
use std::path::PathBuf;

/// How often the list is read while a merge waits for its checks.
const ARMED_EVERY: Duration = Duration::from_secs(60);

/// How long what was read stands before coming back to the page reads again.
const FRESH: Duration = Duration::from_secs(90);

/// The sentence shown when no folder is chosen.
const NO_FOLDER: &str = "Choose a folder first.";

fn wrap(message: Dm) -> Msg {
    Msg::Delivery(message)
}

/// The Delivery layout opened: the pull requests and work items are read now.
pub(super) fn delivery_show(app: &mut App) -> Task<Msg> {
    let fresh =
        app.delivery.error.is_none() && app.delivery.read_at.is_some_and(|at| at.elapsed() < FRESH);
    if fresh {
        return Task::none();
    }
    refresh(app)
}

/// Refreshes private Delivery data at the interval selected in Connected accounts settings.
pub(super) fn delivery_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let interval = if app.delivery.armed.is_some() {
        ARMED_EVERY
    } else {
        Duration::from_secs(app.settings.devops_refresh_minutes.saturating_mul(60))
            .saturating_sub(Duration::from_secs(5))
    };
    let due = app.layout == Layout::Delivery
        && (app.work.mode == crate::work_ui::WorkMode::Pulls || app.delivery.armed.is_some())
        && app
            .delivery
            .read_at
            .is_none_or(|at| now.saturating_duration_since(at) >= interval);
    if due {
        return refresh(app);
    }
    Task::none()
}

/// The data folder and recent folders the reads use.
pub(super) fn read_inputs(app: &App) -> (Option<PathBuf>, Vec<String>) {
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
    crate::work::perform(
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
    crate::work::perform(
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
    if result.is_ok() {
        super::pip_life::happened(app, crate::pip_life::PipEvent::Merged { number: None });
    }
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

/// Branches whose pull request is known to be merged, with the commit it ended on.
fn merged_heads(app: &App) -> HashMap<String, String> {
    app.pr_watch
        .states
        .values()
        .filter(|state| {
            state.phase == "merged" && !state.head_ref.is_empty() && !state.head_sha.is_empty()
        })
        .map(|state| (state.head_ref.clone(), state.head_sha.clone()))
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
    let merged = merged_heads(app);
    crate::work::perform(
        async move {
            let result = list_worktrees(&folder, &open, false, merged);
            (folder, result)
        },
        |(folder, result)| wrap(Dm::CleanupListed(folder, result)),
    )
}

fn cleanup_listed(app: &mut App, folder: String, result: Result<CleanupList, String>) {
    // Another folder was chosen since: its list is not this one.
    if app.settings.folder.as_deref() != Some(folder.as_str()) {
        return;
    }
    match result {
        Err(error) => app.delivery.notice = Some(error),
        Ok(list) if list.candidates.is_empty() => {
            // The notice of the Delivery screen is not seen from the sidebar.
            app.status = wt::empty_text(&recent::label(&folder));
            app.delivery.notice = Some(app.status.clone());
        }
        Ok(list) => {
            let project = recent::label(&folder);
            let mut state = CleanupState::new(&project, &folder, &list);
            state.keep_risky = true;
            app.delivery.cleanup = Some(state);
        }
    }
}

fn refresh_cleanup(app: &mut App) -> Task<Msg> {
    let open = open_paths(app);
    let merged = merged_heads(app);
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return Task::none();
    };
    if state.busy {
        return Task::none();
    }
    state.status = "Fetching from the remote...".to_string();
    let folder = state.folder.clone();
    crate::work::perform(
        async move { list_worktrees(&folder, &open, true, merged) },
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
    let merged = merged_heads(app);
    let Some(state) = app.delivery.cleanup.as_mut() else {
        return Task::none();
    };
    state.ask = None;
    state.busy = true;
    state.status = "Removing…".to_string();
    let folder = state.folder.clone();
    crate::work::perform(
        async move { remove_worktrees(&folder, &open, items, merged) },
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
        Dm::CleanupListed(folder, result) => cleanup_listed(app, folder, result),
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
        Dm::DetailRead(result) => delivery_review_read::detail_read(app, result),
        Dm::ReviewRefreshThreads => return delivery_review_read::refresh_threads(app),
        Dm::ReviewThreadsRead {
            folder,
            number,
            request,
            result,
        } => delivery_review_read::threads_read(app, &folder, number, request, result),
        Dm::Review(message) => return delivery_review::update(app, message),
        Dm::ReviewDetailRead {
            folder,
            number,
            request,
            result,
        } => delivery_review_read::detail_refreshed(app, &folder, number, request, result),
        Dm::OpenPrTool => return open_pr_tool(app),
        Dm::ClosePrTool => {
            app.delivery.pr_tool.open = false;
            app.delivery.pr_tool.card_folder = None;
            app.delivery.pr_tool.created = None;
            app.delivery.pr_tool.request = app.delivery.pr_tool.request.saturating_add(1);
        }
        message @ (Dm::PrOverviewRead { .. }
        | Dm::PrTitle(_)
        | Dm::PrBody(_)
        | Dm::PrBodyEdit(_)
        | Dm::PrBase(_)
        | Dm::PrDraft(_)) => {
            let folder = pr_folder(app).unwrap_or_default();
            let found = match &message {
                Dm::PrOverviewRead {
                    overview: dawsha_devops::flow::Overview::Ready { pr: Some(pr), .. },
                    ..
                } => Some(pr.url.clone()),
                _ => None,
            };
            if !crate::delivery_ui::apply_pr_tool_message(
                &mut app.delivery.pr_tool,
                &folder,
                Some(folder.as_str()).filter(|f| !f.is_empty()),
                message,
            ) {
                return Task::none();
            }
            if let Some(url) = found {
                return super::pr_links::link_folder(app, &folder, &url);
            }
        }
        Dm::CreatePr => return create_pr(app),
        Dm::PrCreated {
            folder,
            request,
            result,
        } => return pr_created(app, &folder, request, result),
        Dm::StartPullRequest => return super::item_start::start_pull_request(app),
        Dm::ChoosePrAgent(agent) => return super::item_start::choose_pr_agent(app, agent),
        Dm::CancelPrAgent => app.delivery.pr_choice = None,
        Dm::CloseDetail => delivery_review::close(app),
        Dm::DiscardPrDraft => {
            app.delivery.pr_tool.folder.clear();
            app.delivery.pr_tool.typed = false;
            return open_pr_tool(app);
        }
        Dm::OpenCreated => {
            let url = app
                .delivery
                .pr_tool
                .created
                .as_ref()
                .and_then(|(_, url)| url.clone());
            if let Some(Err(error)) = url.map(|url| crate::external::open_web_url(&url)) {
                app.delivery.pr_tool.notice = Some(error);
            }
        }
    }
    Task::none()
}

/// The folder the form is for: a reply's own folder when it was opened from one, else the window's.
fn pr_folder(app: &App) -> Option<String> {
    let chosen = app.delivery.pr_tool.card_folder.clone();
    chosen.or_else(|| app.settings.folder.clone())
}

pub(super) fn open_pr_for(app: &mut App, folder: String) -> Task<Msg> {
    app.delivery.pr_tool.card_folder = Some(folder);
    open_pr_tool(app)
}

fn open_pr_tool(app: &mut App) -> Task<Msg> {
    let Some(folder) = pr_folder(app) else {
        app.delivery.notice = Some(NO_FOLDER.to_string());
        return Task::none();
    };
    let state = &mut app.delivery.pr_tool;
    state.open = true;
    if state.folder != folder {
        if state.typed && !(state.title.is_empty() && state.body.is_empty()) {
            return Task::none();
        }
        state.reset(&folder);
    }
    state.busy = true;
    state.notice = None;
    state.request = state.request.saturating_add(1);
    let request = state.request;
    let result_folder = folder.clone();
    crate::work::perform(
        async move { pull_request_overview(&folder) },
        move |overview| {
            wrap(Dm::PrOverviewRead {
                folder: result_folder,
                request,
                overview,
            })
        },
    )
}

fn create_pr(app: &mut App) -> Task<Msg> {
    let Some(folder) = pr_folder(app) else {
        app.delivery.pr_tool.notice = Some(NO_FOLDER.to_string());
        return Task::none();
    };
    let state = &mut app.delivery.pr_tool;
    if state.busy || state.folder != folder {
        return Task::none();
    }
    let (title, body, base, draft) = (
        state.title.clone(),
        state.body.clone(),
        state.base.trim().to_string(),
        state.draft,
    );
    if let Some(problem) = dawsha_devops::prflow::request_problem_create(&title, &body, &base) {
        state.notice = Some(problem.to_string());
        return Task::none();
    }
    state.busy = true;
    state.notice = Some("Opening a pull request…".to_string());
    state.request = state.request.saturating_add(1);
    let request = state.request;
    let result_folder = folder.clone();
    crate::work::perform(
        async move { create_pull_request(&folder, &title, &body, &base, draft) },
        move |result| {
            wrap(Dm::PrCreated {
                folder: result_folder,
                request,
                result,
            })
        },
    )
}

fn pr_created(
    app: &mut App,
    folder: &str,
    request: u64,
    result: dawsha_devops::flow::ActionResult,
) -> Task<Msg> {
    if pr_folder(app).as_deref() != Some(folder)
        || app.delivery.pr_tool.request != request
        || !app.delivery.pr_tool.open
    {
        return Task::none();
    }
    app.delivery.pr_tool.busy = false;
    match result {
        dawsha_devops::flow::ActionResult::Done { message, url } => {
            let tool = &mut app.delivery.pr_tool;
            tool.reset_form();
            tool.created = Some((message, url.clone()));
            let link = url.map_or_else(Task::none, |url| {
                super::pr_links::link_folder(app, folder, &url)
            });
            Task::batch([link, open_pr_tool(app)])
        }
        dawsha_devops::flow::ActionResult::Refused { error } => {
            app.delivery.pr_tool.notice = Some(error);
            Task::none()
        }
    }
}

fn open_detail(app: &mut App, index: usize) -> Task<Msg> {
    let Some(row) = app.delivery.prs.get(index).cloned() else {
        return Task::none();
    };
    let url = row.url.clone();
    let task = delivery_review::open(app, &row.folder, row.number, row.provider, false);
    delivery_review::update_detail(app, |pane| pane.url = url);
    task
}
