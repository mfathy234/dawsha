//! The pull request review screen's messages: opening and leaving it, drafts, the confirms before anything is posted, and
//! the reads and writes, which run off the window's thread.

use iced::widget::text_editor;
use iced::Task;

use super::delivery::read_inputs;
use super::delivery_review_read;
use super::{App, Layout, Msg};
use crate::delivery_detail::{DetailPane, DetailView};
use crate::delivery_load::{act_on_pull_request, load_pull_request};
use crate::delivery_review::{
    submit_plan, submit_problem, without_sent, Confirm, Draft, ReviewMsg, Target,
};
use crate::delivery_ui::{DeliveryMsg as Dm, PrAgentChoice};
use dawsha_devops::model::{ProviderKind, ReviewVote};
use dawsha_devops::runtime::{validate_action, DevopsAction};

const OPEN_COMPOSER: &str = "Save or cancel the open draft before starting another.";
const UNSAVED_COMPOSER: &str = "Save or cancel the open draft before submitting.";
const UNPLACED: &str = "Discard the drafts on changed lines, in Conversation, before submitting.";

pub(super) fn wrap(message: Dm) -> Msg {
    Msg::Delivery(message)
}

/// Opens one pull request. Drafts written for it earlier come back.
pub(super) fn open(
    app: &mut App,
    folder: &str,
    number: u64,
    provider: Option<ProviderKind>,
    from_board: bool,
) -> Task<Msg> {
    keep_drafts(app);
    let mut pane = DetailPane::loading(folder, number, provider);
    pane.from_board = from_board;
    let text = match app
        .delivery
        .kept_drafts
        .remove(&(folder.to_string(), number))
    {
        Some((drafts, composer)) => {
            pane.drafts = drafts;
            pane.composer = composer;
            pane.composer
                .as_ref()
                .map_or("", |draft| draft.text.as_str())
        }
        None => "",
    };
    app.delivery.review_editor = text_editor::Content::with_text(text);
    pane.action_request = app.delivery.next_review_request();
    app.delivery.detail = Some(pane);
    let (user_data, folders) = read_inputs(app);
    let folder = folder.to_string();
    Task::perform(
        async move { load_pull_request(user_data.as_deref(), &folders, &folder, number).map(Box::new) },
        |result| wrap(Dm::DetailRead(result)),
    )
}

/// Puts the open review's unsent text aside, so leaving the screen loses nothing.
fn keep_drafts(app: &mut App) {
    if let Some(pane) = app.delivery.detail.as_ref() {
        if !pane.drafts.is_empty() || pane.composer.is_some() {
            app.delivery.kept_drafts.insert(
                (pane.folder.clone(), pane.number),
                (pane.drafts.clone(), pane.composer.clone()),
            );
        }
    }
}

pub(super) fn close(app: &mut App) {
    keep_drafts(app);
    if app
        .delivery
        .detail
        .take()
        .is_some_and(|pane| pane.from_board)
    {
        app.layout = Layout::TeamBoard;
    }
}

pub(super) fn update_detail(app: &mut App, change: impl FnOnce(&mut DetailPane)) {
    if let Some(pane) = app.delivery.detail.as_mut() {
        change(pane);
    }
}

fn say(app: &mut App, message: &str) {
    update_detail(app, |pane| pane.action_notice = Some(message.to_string()));
}

pub(super) fn update(app: &mut App, message: ReviewMsg) -> Task<Msg> {
    match message {
        ReviewMsg::SelectFile(path) => update_detail(app, |pane| {
            pane.selected = path;
            pane.cursor = None;
        }),
        ReviewMsg::Split(split) => app.delivery.review_split = split,
        ReviewMsg::MoveLine(step) => return move_line(app, step),
        ReviewMsg::CommentHere => {
            let at = app
                .delivery
                .detail
                .as_ref()
                .and_then(|pane| pane.cursor.clone());
            if let Some(at) = at {
                compose(app, Target::Line(at));
            }
        }
        ReviewMsg::Hover(at) => update_detail(app, |pane| pane.hovered = Some(at)),
        ReviewMsg::Unhover(at) => update_detail(app, |pane| {
            if pane.hovered.as_ref() == Some(&at) {
                pane.hovered = None;
            }
        }),
        ReviewMsg::Compose(target) => compose(app, target),
        ReviewMsg::Edit(action) => edit(app, action),
        ReviewMsg::SaveDraft => save_draft(app),
        ReviewMsg::CancelDraft => update_detail(app, |pane| pane.composer = None),
        ReviewMsg::Discard(target) => update_detail(app, |pane| {
            pane.drafts.retain(|draft| draft.target != target);
            if pane
                .composer
                .as_ref()
                .is_some_and(|draft| draft.target == target)
            {
                pane.composer = None;
            }
        }),
        ReviewMsg::ToggleThread(id) => update_detail(app, |pane| {
            if !pane.collapsed.remove(&id) {
                pane.collapsed.insert(id);
            }
        }),
        ReviewMsg::AskSubmit(vote) => ask_submit(app, vote),
        ReviewMsg::AskResolve(id) => ask(app, Confirm::Resolve(id)),
        ReviewMsg::AskRerun(id) => ask(app, Confirm::Rerun(id)),
        ReviewMsg::Cancel => update_detail(app, |pane| pane.confirm = None),
        ReviewMsg::Confirm => return confirmed(app),
        ReviewMsg::FixThread(id) => fix_thread(app, &id),
        ReviewMsg::OpenInBrowser => open_in_browser(app),
        ReviewMsg::Sent {
            folder,
            number,
            request,
            sent,
            result,
        } => return finished(app, &folder, number, request, &sent, result),
    }
    Task::none()
}

/// Steps the cursor over the changed lines of the file shown, and keeps it roughly in view.
fn move_line(app: &mut App, step: i32) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    let Some(file) = pane
        .view
        .as_ref()
        .and_then(|view| view.files.iter().find(|file| file.path == pane.selected))
    else {
        return Task::none();
    };
    let lines: Vec<_> = file.hunks.iter().flat_map(|hunk| &hunk.lines).collect();
    let changed: Vec<(usize, _)> = lines
        .iter()
        .enumerate()
        .filter_map(|(row, line)| Some((row, line.anchor(&file.path)?)))
        .collect();
    let Some(last) = changed.len().checked_sub(1) else {
        return Task::none();
    };
    let next = match changed
        .iter()
        .position(|(_, at)| Some(at) == pane.cursor.as_ref())
    {
        Some(at) if step < 0 => at.saturating_sub(1),
        Some(at) => (at + 1).min(last),
        None => 0,
    };
    let (row, at) = changed[next].clone();
    pane.cursor = Some(at);
    let y = row as f32 / lines.len().saturating_sub(1).max(1) as f32;
    iced::widget::operation::snap_to(
        iced::widget::Id::new(crate::delivery_review::SCROLL_ID),
        iced::widget::scrollable::RelativeOffset { x: 0.0, y },
    )
}

fn open_in_browser(app: &mut App) {
    let url = app
        .delivery
        .detail
        .as_ref()
        .and_then(|pane| pane.view.as_ref())
        .map(|view| view.url.clone());
    if let Some(url) = url {
        if let Err(error) = crate::external::open_web_url(&url) {
            say(app, &error);
        }
    }
}

fn compose(app: &mut App, target: Target) {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return;
    };
    let other = pane
        .composer
        .as_ref()
        .is_some_and(|draft| draft.target != target && !draft.text.trim().is_empty());
    if other {
        pane.action_notice = Some(OPEN_COMPOSER.to_string());
        return;
    }
    if pane
        .composer
        .as_ref()
        .is_some_and(|draft| draft.target == target)
    {
        return;
    }
    let text = pane
        .drafts
        .iter()
        .find(|draft| draft.target == target)
        .map(|draft| draft.text.clone())
        .unwrap_or_default();
    let head_sha = pane
        .view
        .as_ref()
        .map(|view| view.head_sha.clone())
        .unwrap_or_default();
    if let Target::Reply(id) = &target {
        pane.collapsed.remove(id);
    }
    app.delivery.review_editor = text_editor::Content::with_text(&text);
    pane.action_notice = None;
    pane.composer = Some(Draft {
        target,
        text,
        head_sha,
    });
}

fn edit(app: &mut App, action: text_editor::Action) {
    let Some(draft) = app
        .delivery
        .detail
        .as_mut()
        .and_then(|pane| pane.composer.as_mut())
    else {
        return;
    };
    let changes = action.is_edit();
    app.delivery.review_editor.perform(action);
    if changes {
        draft.text = app
            .delivery
            .review_editor
            .text()
            .trim_end_matches('\n')
            .to_string();
    }
}

fn save_draft(app: &mut App) {
    update_detail(app, |pane| {
        let Some(mut draft) = pane.composer.clone() else {
            return;
        };
        draft.text = draft.text.trim().to_string();
        if draft.text.is_empty() {
            pane.action_notice = Some("Enter a comment before saving.".to_string());
            return;
        }
        pane.composer = None;
        pane.drafts.retain(|item| item.target != draft.target);
        pane.drafts.push(draft);
    });
}

fn ask(app: &mut App, confirm: Confirm) {
    update_detail(app, |pane| {
        if !pane.action_busy {
            pane.confirm = Some(confirm);
        }
    });
}

fn ask_submit(app: &mut App, vote: ReviewVote) {
    let Some(pane) = app.delivery.detail.as_ref() else {
        return;
    };
    let Some(view) = pane.view.as_ref() else {
        return;
    };
    let typing = pane
        .composer
        .as_ref()
        .is_some_and(|draft| !draft.text.trim().is_empty());
    let problem = if typing {
        Some(UNSAVED_COMPOSER)
    } else if !view.unplaced(&pane.drafts).is_empty() {
        Some(UNPLACED)
    } else {
        submit_problem(pane.provider, vote, &pane.drafts)
    };
    match problem {
        Some(problem) => say(app, problem),
        None if pane.drafts.is_empty() && vote == ReviewVote::Comment => {}
        None => ask(app, Confirm::Submit(vote)),
    }
}

/// What a confirmed question sends, with the drafts each write carries.
fn plan_of(
    pane: &DetailPane,
    view: &DetailView,
    confirm: Confirm,
) -> Vec<(DevopsAction, Vec<Draft>)> {
    match confirm {
        Confirm::Submit(vote) => submit_plan(pane.provider, vote, &view.head_sha, &pane.drafts),
        Confirm::Resolve(thread_id) => vec![(DevopsAction::Resolve { thread_id }, Vec::new())],
        Confirm::Rerun(pipeline_id) => vec![(DevopsAction::Rerun { pipeline_id }, Vec::new())],
    }
}

fn confirmed(app: &mut App) -> Task<Msg> {
    let request = app.delivery.next_review_request();
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    let Some(confirm) = pane.confirm.take() else {
        return Task::none();
    };
    let Some(view) = pane.view.as_ref() else {
        return Task::none();
    };
    let plan = plan_of(pane, view, confirm);
    if plan.iter().any(|(action, _)| !validate_action(action)) {
        pane.action_notice =
            Some("Review details are incomplete or exceed the 32,000 character limit.".to_string());
        return Task::none();
    }
    pane.action_request = request;
    pane.action_busy = true;
    pane.action_notice = Some("Sending to the pull request…".to_string());
    let folder = pane.folder.clone();
    let asked = folder.clone();
    let number = pane.number;
    let (user_data, folders) = read_inputs(app);
    Task::perform(
        async move {
            let mut sent = Vec::new();
            for (action, drafts) in plan {
                let done =
                    act_on_pull_request(user_data.as_deref(), &folders, &asked, number, &action);
                if let Err(error) = done {
                    return (sent, Err(error));
                }
                sent.extend(drafts);
            }
            (sent, Ok(()))
        },
        move |(sent, result)| {
            wrap(Dm::Review(ReviewMsg::Sent {
                folder,
                number,
                request,
                sent,
                result,
            }))
        },
    )
}

fn finished(
    app: &mut App,
    folder: &str,
    number: u64,
    request: u64,
    sent: &[Draft],
    result: Result<(), String>,
) -> Task<Msg> {
    if let Some(kept) = app
        .delivery
        .kept_drafts
        .get_mut(&(folder.to_string(), number))
    {
        kept.0 = without_sent(&kept.0, sent);
    }
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    if pane.folder != folder || pane.number != number {
        return Task::none();
    }
    pane.drafts = without_sent(&pane.drafts, sent);
    if pane.action_request != request {
        return Task::none();
    }
    pane.action_busy = false;
    match result {
        Ok(()) => {
            pane.action_notice = Some("Sent to the pull request.".to_string());
        }
        Err(error) => pane.action_notice = Some(error),
    }
    delivery_review_read::refresh_detail(app)
}

fn fix_thread(app: &mut App, id: &str) {
    let Some(pane) = app.delivery.detail.as_ref() else {
        return;
    };
    let Some(view) = pane.view.as_ref() else {
        return;
    };
    let Some(thread) = view.threads.iter().find(|thread| thread.id == id) else {
        return;
    };
    let said = thread
        .comments
        .iter()
        .map(|comment| format!("{}: {}", comment.author, comment.text))
        .collect::<Vec<_>>()
        .join("\n");
    let place = thread.anchor.as_ref().map_or_else(String::new, |anchor| {
        format!(" on {}:{}", anchor.path, anchor.line)
    });
    let prompt = format!(
        "Fix the review comment{place} of pull request #{} ({} into {}).\n\n{}",
        view.number,
        view.branch,
        view.target,
        crate::delivery_start::quoted_data(&said)
    );
    app.delivery.pr_choice = Some(PrAgentChoice {
        folder: pane.folder.clone(),
        number: view.number,
        title: view.title.clone(),
        launcher: app.delivery.last_item_launcher,
        prompt,
        branch: view.branch.clone(),
        target: view.target.clone(),
        head_sha: view.head_sha.clone(),
        provider: pane.provider,
    });
}
