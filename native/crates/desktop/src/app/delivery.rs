//! The Delivery layout's messages: the pull requests and work items read when the layout opens, on Refresh and on a minute's
//! tick while a merge waits for its checks; the merge confirm; and the Clean up worktrees dialog. Each read and write runs off
//! the window's thread.

use std::time::{Duration, Instant};

use iced::Task;

use super::{App, Layout, Msg};
use crate::delivery_detail::{detail_view, DetailPane, DetailView};
use crate::delivery_load::{
    act_on_pull_request, create_pull_request, list_worktrees, load_delivery, load_pull_request,
    load_review_threads, merge_pull_request, pull_request_overview, remove_worktrees, DeliveryLoad,
};
use crate::delivery_seen::{load_seen, save_seen, seen_path, unread_rows};
use crate::delivery_ui::{self as ui, Armed, DeliveryMsg as Dm};
use crate::recent;
use crate::worktrees_ui::{self as wt, CleanupAsk, CleanupState};
use dawsha_devops::model::{LineAnchor, LineComment, PullRequestDetail, ReviewVote};
use dawsha_devops::runtime::DevopsAction;
use dawsha_workspace::{CleanupItem, CleanupList, CleanupOutcome};
use std::path::PathBuf;

/// The sentence shown when no folder is chosen.
const NO_FOLDER: &str = "Choose a folder first.";

fn wrap(message: Dm) -> Msg {
    Msg::Delivery(message)
}

/// The Delivery layout opened: the pull requests and work items are read now.
pub(super) fn delivery_show(app: &mut App) -> Task<Msg> {
    refresh(app)
}

/// Refreshes private Delivery data at the interval selected in Connected accounts settings.
pub(super) fn delivery_tick(app: &mut App, now: Instant) -> Task<Msg> {
    let interval = Duration::from_secs(app.settings.devops_refresh_minutes.saturating_mul(60))
        .saturating_sub(Duration::from_secs(5));
    let due = app.layout == Layout::Delivery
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
            let folder = app
                .settings
                .folder
                .as_deref()
                .map_or_else(String::new, str::to_string);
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
        Dm::ReviewRefreshThreads => return refresh_review_threads(app),
        Dm::ReviewThreadsRead {
            folder,
            number,
            request,
            result,
        } => review_threads_read(app, &folder, number, request, result),
        input @ (Dm::ReviewReplyText(_)
        | Dm::ReviewReplyThread(_)
        | Dm::ReviewLinePath(_)
        | Dm::ReviewLineNumber(_)
        | Dm::ReviewLineSide(_)
        | Dm::ReviewLineText(_)) => update_detail(app, |pane| {
            crate::delivery_detail::apply_review_input(pane, input);
        }),
        Dm::ReviewReply => return review_reply(app),
        Dm::ReviewVote(vote) => return review_vote(app, vote),
        Dm::ReviewResolve(thread) => {
            return start_review_action(
                app,
                DevopsAction::Resolve { thread_id: thread },
                "Resolve thread",
            )
        }
        Dm::ReviewRerun(pipeline) => {
            return start_review_action(
                app,
                DevopsAction::Rerun {
                    pipeline_id: pipeline,
                },
                "Run pipeline again",
            )
        }
        Dm::ReviewActionFinished {
            folder,
            number,
            request,
            action,
            submitted_text,
            result,
        } => {
            return review_action_finished(
                app,
                &folder,
                number,
                request,
                &action,
                submitted_text,
                result,
            )
        }
        Dm::ReviewDetailRead {
            folder,
            number,
            request,
            result,
        } => return review_detail_read(app, &folder, number, request, result),
        Dm::OpenPrTool => return open_pr_tool(app),
        Dm::ClosePrTool => {
            app.delivery.pr_tool.open = false;
            app.delivery.pr_tool.request = app.delivery.pr_tool.request.saturating_add(1);
        }
        message @ (Dm::PrOverviewRead { .. }
        | Dm::PrTitle(_)
        | Dm::PrBody(_)
        | Dm::PrBodyEdit(_)
        | Dm::PrBase(_)
        | Dm::PrDraft(_)) => {
            let folder = app.settings.folder.clone().unwrap_or_default();
            if !crate::delivery_ui::apply_pr_tool_message(
                &mut app.delivery.pr_tool,
                &folder,
                app.settings.folder.as_deref(),
                message,
            ) {
                return Task::none();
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
        Dm::CloseDetail => app.delivery.detail = None,
    }
    Task::none()
}

fn open_pr_tool(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.settings.folder.clone() else {
        app.delivery.notice = Some(NO_FOLDER.to_string());
        return Task::none();
    };
    let state = &mut app.delivery.pr_tool;
    state.open = true;
    state.busy = true;
    state.notice = None;
    state.request = state.request.saturating_add(1);
    let request = state.request;
    let result_folder = folder.clone();
    Task::perform(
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
    let Some(folder) = app.settings.folder.clone() else {
        app.delivery.pr_tool.notice = Some(NO_FOLDER.to_string());
        return Task::none();
    };
    let state = &mut app.delivery.pr_tool;
    if state.busy {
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
    Task::perform(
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
    if app.settings.folder.as_deref() != Some(folder)
        || app.delivery.pr_tool.request != request
        || !app.delivery.pr_tool.open
    {
        return Task::none();
    }
    app.delivery.pr_tool.busy = false;
    match result {
        dawsha_devops::flow::ActionResult::Done { message, url } => {
            app.delivery.pr_tool.notice =
                Some(url.map_or(message.clone(), |link| format!("{message} {link}")));
            open_pr_tool(app)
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

fn refresh_review_threads(app: &mut App) -> Task<Msg> {
    if app
        .delivery
        .detail
        .as_ref()
        .is_none_or(|pane| pane.view.is_none() || pane.action_busy)
    {
        return Task::none();
    }
    let request = app.delivery.next_review_request();
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    pane.action_request = request;
    pane.action_busy = true;
    pane.action_notice = None;
    let folder = pane.folder.clone();
    let request_folder = folder.clone();
    let number = pane.number;
    let (user_data, folders) = read_inputs(app);
    Task::perform(
        async move { load_review_threads(user_data.as_deref(), &folders, &request_folder, number) },
        move |result| {
            wrap(Dm::ReviewThreadsRead {
                folder,
                number,
                request,
                result,
            })
        },
    )
}

fn review_threads_read(
    app: &mut App,
    folder: &str,
    number: u64,
    request: u64,
    result: Result<Vec<dawsha_devops::model::ReviewThread>, String>,
) {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return;
    };
    if pane.folder != folder || pane.number != number || pane.action_request != request {
        return;
    }
    pane.action_busy = false;
    match result {
        Ok(threads) => {
            if let Some(view) = pane.view.as_mut() {
                let added = crate::delivery_detail::refresh_threads(view, &threads);
                pane.action_notice = Some(if added == 0 {
                    "Review threads are up to date.".to_string()
                } else {
                    format!("Review threads updated. {added} new comments.")
                });
            }
        }
        Err(error) => pane.action_notice = Some(error),
    }
}

fn review_reply(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_ref() else {
        return Task::none();
    };
    if pane.reply_thread.is_empty() || pane.reply_text.trim().is_empty() {
        update_detail(app, |pane| {
            pane.action_notice = Some("Choose a thread and write a reply first.".to_string())
        });
        return Task::none();
    }
    let action = DevopsAction::Reply {
        thread_id: pane.reply_thread.clone(),
        text: pane.reply_text.clone(),
    };
    start_review_action(app, action, "Reply")
}

fn review_vote(app: &mut App, vote: ReviewVote) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_ref() else {
        return Task::none();
    };
    let Some(view) = pane.view.as_ref() else {
        return Task::none();
    };
    let mut comments = Vec::new();
    if !pane.line_text.trim().is_empty() {
        let Ok(line) = pane.line_number.trim().parse::<u64>() else {
            update_detail(app, |pane| {
                pane.action_notice =
                    Some("Enter a valid line number for the line comment.".to_string())
            });
            return Task::none();
        };
        if pane.line_path.trim().is_empty()
            || !view
                .changed_files
                .iter()
                .any(|path| path == pane.line_path.trim())
            || line == 0
        {
            update_detail(app, |pane| {
                pane.action_notice = Some(
                    "Choose a changed file and enter a line number greater than zero for the line comment."
                        .to_string(),
                )
            });
            return Task::none();
        }
        comments.push(LineComment {
            anchor: LineAnchor {
                path: pane.line_path.trim().to_string(),
                line,
                side: pane.line_side,
            },
            text: pane.line_text.clone(),
        });
    }
    let action = DevopsAction::Review {
        vote,
        text: pane.reply_text.clone(),
        comments,
        head_sha: (!view.head_sha.is_empty()).then(|| view.head_sha.clone()),
    };
    start_review_action(
        app,
        action,
        match vote {
            ReviewVote::Approve => "Approve",
            ReviewVote::RequestChanges => "Request changes",
            ReviewVote::Comment => "Comment",
        },
    )
}

fn start_review_action(app: &mut App, action: DevopsAction, label: &str) -> Task<Msg> {
    if app
        .delivery
        .detail
        .as_ref()
        .is_none_or(|pane| pane.action_busy)
    {
        return Task::none();
    }
    if !dawsha_devops::runtime::validate_action(&action) {
        update_detail(app, |pane| {
            pane.action_notice = Some(
                "Review details are incomplete or exceed the 32,000 character limit.".to_string(),
            )
        });
        return Task::none();
    }
    let request = app.delivery.next_review_request();
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    pane.action_request = request;
    pane.action_busy = true;
    pane.action_notice = Some("Sending to the pull request…".to_string());
    let folder = pane.folder.clone();
    let request_folder = folder.clone();
    let number = pane.number;
    let action_name = label.to_string();
    let submitted_text = match &action {
        DevopsAction::Reply { text, .. } => Some(text.clone()),
        DevopsAction::Review { text, .. } if !text.is_empty() => Some(text.clone()),
        _ => None,
    };
    let (user_data, folders) = read_inputs(app);
    Task::perform(
        async move {
            act_on_pull_request(
                user_data.as_deref(),
                &folders,
                &request_folder,
                number,
                &action,
            )
        },
        move |result| {
            wrap(Dm::ReviewActionFinished {
                folder,
                number,
                request,
                action: action_name,
                submitted_text,
                result,
            })
        },
    )
}

fn review_action_finished(
    app: &mut App,
    folder: &str,
    number: u64,
    request: u64,
    action: &str,
    submitted_text: Option<String>,
    result: Result<(), String>,
) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    if pane.folder != folder || pane.number != number || pane.action_request != request {
        return Task::none();
    }
    pane.action_busy = false;
    match result {
        Ok(()) => {
            pane.action_notice = Some(format!("{action} sent."));
            if submitted_text
                .as_deref()
                .is_some_and(|text| text == pane.reply_text)
            {
                pane.reply_text.clear();
            }
            refresh_review_detail(app)
        }
        Err(error) => {
            pane.action_notice = Some(error);
            Task::none()
        }
    }
}

fn refresh_review_detail(app: &mut App) -> Task<Msg> {
    if app.delivery.detail.is_none() {
        return Task::none();
    }
    let request = app.delivery.next_review_request();
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    pane.action_request = request;
    pane.action_busy = true;
    let folder = pane.folder.clone();
    let request_folder = folder.clone();
    let number = pane.number;
    let (user_data, folders) = read_inputs(app);
    Task::perform(
        async move {
            load_pull_request(user_data.as_deref(), &folders, &request_folder, number).map(Box::new)
        },
        move |result| {
            wrap(Dm::ReviewDetailRead {
                folder,
                number,
                request,
                result,
            })
        },
    )
}

fn review_detail_read(
    app: &mut App,
    folder: &str,
    number: u64,
    request: u64,
    result: Result<Box<PullRequestDetail>, String>,
) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    if pane.folder != folder || pane.number != number || pane.action_request != request {
        return Task::none();
    }
    pane.action_busy = false;
    match result {
        Ok(detail) => {
            let provider = pane.provider;
            let view = detail_view(&detail, provider);
            mark_reviewed(app, &view);
            update_detail(app, |pane| {
                pane.view = Some(view);
                pane.error = None;
            });
        }
        Err(error) => update_detail(app, |pane| pane.action_notice = Some(error)),
    }
    Task::none()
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
