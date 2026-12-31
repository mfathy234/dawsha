//! The review screen's reads: the pull request, its threads, and the count of comments already read.

use iced::Task;

use super::delivery::read_inputs;
use super::delivery_review::{update_detail, wrap};
use super::{App, Msg};
use crate::delivery_detail::{detail_view, DetailView};
use crate::delivery_load::{load_pull_request, load_review_threads};
use crate::delivery_seen::{load_seen, save_seen, seen_path};
use crate::delivery_ui::DeliveryMsg as Dm;
use dawsha_devops::model::{PullRequestDetail, ReviewThread};

fn show(app: &mut App, detail: &PullRequestDetail) {
    let provider = app.delivery.detail.as_ref().and_then(|pane| pane.provider);
    let view = detail_view(detail, provider);
    mark_reviewed(app, &view);
    update_detail(app, |pane| {
        if pane.view.is_none() {
            pane.collapsed = view
                .threads
                .iter()
                .filter(|thread| thread.resolved)
                .map(|thread| thread.id.clone())
                .collect();
        }
        if !view.files.iter().any(|file| file.path == pane.selected) {
            pane.selected = view
                .files
                .first()
                .map(|file| file.path.clone())
                .unwrap_or_default();
            pane.cursor = None;
            pane.hovered = None;
        }
        pane.view = Some(view);
        pane.error = None;
    });
    super::delivery_guide::opened(app);
}

pub(super) fn detail_read(app: &mut App, result: Result<Box<PullRequestDetail>, String>) {
    let asked = |detail: &PullRequestDetail| {
        app.delivery
            .detail
            .as_ref()
            .is_some_and(|pane| pane.number == detail.pull.id)
    };
    match result {
        Ok(detail) if asked(&detail) => show(app, &detail),
        Ok(_) => {}
        Err(error) => update_detail(app, |pane| {
            if pane.view.is_none() {
                pane.error = Some(error);
            }
        }),
    }
}

pub(super) fn refresh_threads(app: &mut App) -> Task<Msg> {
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
    let asked = folder.clone();
    let number = pane.number;
    let (user_data, folders) = read_inputs(app);
    crate::work::perform(
        async move { load_review_threads(user_data.as_deref(), &folders, &asked, number) },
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

pub(super) fn threads_read(
    app: &mut App,
    folder: &str,
    number: u64,
    request: u64,
    result: Result<Vec<ReviewThread>, String>,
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

pub(super) fn refresh_detail(app: &mut App) -> Task<Msg> {
    let request = app.delivery.next_review_request();
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    pane.action_request = request;
    pane.action_busy = true;
    let folder = pane.folder.clone();
    let asked = folder.clone();
    let number = pane.number;
    let (user_data, folders) = read_inputs(app);
    crate::work::perform(
        async move { load_pull_request(user_data.as_deref(), &folders, &asked, number).map(Box::new) },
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

pub(super) fn detail_refreshed(
    app: &mut App,
    folder: &str,
    number: u64,
    request: u64,
    result: Result<Box<PullRequestDetail>, String>,
) {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return;
    };
    if pane.folder != folder || pane.number != number || pane.action_request != request {
        return;
    }
    pane.action_busy = false;
    match result {
        Ok(detail) => show(app, &detail),
        Err(error) => update_detail(app, |pane| pane.action_notice = Some(error)),
    }
}

/// Records the pull request's comments as read, as Dawsha 1 does when its review view shows, and clears the row's count.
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
