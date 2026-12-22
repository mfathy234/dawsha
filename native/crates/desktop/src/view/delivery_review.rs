//! The pull request review page: the header with its votes, the changed files, the conversation and the diff with
//! comment boxes where they belong, and the bar of drafts waiting to be sent.

use super::delivery_review_body::Page;
use crate::app::Msg;
use crate::delivery_detail::{DetailPane, DetailView, FileView, LOADING_DETAIL};
use crate::delivery_review::{vote_label, Confirm, ReviewMsg as Rm, Target};
use crate::delivery_ui::{DeliveryMsg as Dm, DeliveryState};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::model::{PipelineStatus, ProviderKind, ReviewVote};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const FILES_WIDTH: f32 = 260.0;

pub(super) fn act(message: Rm) -> Msg {
    Msg::Delivery(Dm::Review(message))
}

fn delivery(message: Dm) -> Msg {
    Msg::Delivery(message)
}

pub(super) fn one_line(look: &Look, role: Role, ink: Ink, text: String) -> Element<'static, Msg> {
    container(ui::line(look, role, ink, text))
        .width(Length::Fill)
        .clip(true)
        .into()
}

fn header(pane: &DetailPane, look: &Look) -> Element<'static, Msg> {
    let back = if pane.from_board { "Board" } else { "Reviews" };
    let mut bar = row![
        ui::btn(look, Kind::Ghost, back)
            .icon(ui::icons::CHEVRON_LEFT)
            .on_press(delivery(Dm::CloseDetail)),
        Space::new().width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if pane.view.is_some() {
        let idle = !pane.action_busy;
        bar = bar
            .push(
                ui::btn(look, Kind::Ghost, "Start a session on this")
                    .on_press(delivery(Dm::StartPullRequest)),
            )
            .push(ui::btn(look, Kind::Ghost, "Open in browser").on_press(act(Rm::OpenInBrowser)))
            .push(
                ui::btn(look, Kind::Ghost, "Comment")
                    .on_press_maybe(idle.then(|| act(Rm::Compose(Target::Overall)))),
            )
            .push(
                ui::btn(look, Kind::Ghost, "Request changes")
                    .on_press_maybe(idle.then(|| act(Rm::AskSubmit(ReviewVote::RequestChanges)))),
            );
        if pane.drafts.is_empty() {
            bar = bar.push(
                ui::btn(look, Kind::Primary, "Approve")
                    .on_press_maybe(idle.then(|| act(Rm::AskSubmit(ReviewVote::Approve)))),
            );
        }
    }
    bar.into()
}

fn summary(pane: &DetailPane, view: &DetailView, look: &Look) -> Element<'static, Msg> {
    let place = match pane.provider {
        Some(ProviderKind::Azure) => "Azure DevOps",
        _ => "GitHub",
    };
    let facts = [view.pipeline.clone(), view.reviewers.clone()]
        .into_iter()
        .filter(|fact| !fact.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let mut lines = column![
        one_line(look, Role::PageTitle, Ink::Text, view.title.clone()),
        one_line(
            look,
            Role::Secondary,
            Ink::Text2,
            format!("{} · #{} on {place}", view.byline, view.number)
        ),
        one_line(
            look,
            Role::Secondary,
            if view.pipeline_status == PipelineStatus::Failed {
                Ink::Danger
            } else {
                Ink::Text3
            },
            facts
        ),
    ]
    .spacing(ui::tokens::SP1);
    for notice in &view.notices {
        lines = lines.push(ui::callout(look, ui::Severity::Info, notice.clone(), None));
    }
    if let Some(notice) = &pane.action_notice {
        lines = lines.push(ui::callout(look, ui::Severity::Info, notice.clone(), None));
    }
    lines.into()
}

fn comments_on(view: &DetailView, path: &str) -> usize {
    view.threads
        .iter()
        .filter(|thread| {
            thread
                .anchor
                .as_ref()
                .is_some_and(|anchor| anchor.path == path)
        })
        .map(|thread| thread.comments.len())
        .sum()
}

fn file_row(
    view: &DetailView,
    file: &FileView,
    selected: &str,
    look: &Look,
) -> Element<'static, Msg> {
    let (folder, name) = match file.path.rsplit_once('/') {
        Some((folder, name)) => (folder.to_string(), name.to_string()),
        None => (String::new(), file.path.clone()),
    };
    let comments = comments_on(view, &file.path);
    let counts = format!("+{} −{}", file.added, file.removed);
    let second = match (folder.is_empty(), comments) {
        (_, 0) => folder,
        (true, 1) => "1 comment".to_string(),
        (true, count) => format!("{count} comments"),
        (false, 1) => format!("{folder} · 1 comment"),
        (false, count) => format!("{folder} · {count} comments"),
    };
    let mut item = ui::list_row(look, name)
        .light()
        .meta(counts)
        .selected(file.path == selected)
        .on_press(act(Rm::SelectFile(file.path.clone())));
    if !second.is_empty() {
        item = item.secondary(second);
    }
    item.into()
}

fn files(view: &DetailView, selected: &str, look: &Look) -> Element<'static, Msg> {
    let count = view.files.len();
    let title = if count == 1 {
        "1 file changed".to_string()
    } else {
        format!("{count} files changed")
    };
    let mut list = column![ui::group_header(look, title, vec![])].spacing(ui::tokens::SP_H);
    for file in &view.files {
        list = list.push(file_row(view, file, selected, look));
    }
    container(ui::scroll(look, list))
        .width(Length::Fixed(FILES_WIDTH))
        .into()
}

fn draft_bar(pane: &DetailPane, look: &Look) -> Option<Element<'static, Msg>> {
    if pane.drafts.is_empty() {
        return None;
    }
    let count = pane.drafts.len();
    let words = if count == 1 {
        "1 comment ready to send".to_string()
    } else {
        format!("{count} comments ready to send")
    };
    let idle = !pane.action_busy;
    Some(
        column![
            ui::seam(look),
            row![
                one_line(look, Role::Label, Ink::Text, words),
                ui::btn(look, Kind::Ghost, "Submit review")
                    .on_press_maybe(idle.then(|| act(Rm::AskSubmit(ReviewVote::Comment)))),
                ui::btn(look, Kind::Primary, "Approve")
                    .on_press_maybe(idle.then(|| act(Rm::AskSubmit(ReviewVote::Approve)))),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(ui::tokens::SP2)
        .into(),
    )
}

/// The review page of the open pull request.
pub(super) fn page<'a>(
    state: &'a DeliveryState,
    pane: &'a DetailPane,
    look: &Look,
) -> Element<'a, Msg> {
    let mut content = column![header(pane, look)].spacing(ui::tokens::SP3);
    match (&pane.view, &pane.error) {
        (Some(view), _) => {
            let page = Page {
                pane,
                view,
                state,
                look: *look,
            };
            let mut main = column(page.conversation()).spacing(ui::tokens::SP3);
            main = main.push(ui::seam(look));
            main = main.push(column(page.diff()).spacing(ui::tokens::SP_H));
            content = content
                .push(summary(pane, view, look))
                .push(ui::seam(look))
                .push(
                    row![
                        files(view, &pane.selected, look),
                        ui::seam_v(look),
                        container(ui::scroll(look, main)).width(Length::Fill),
                    ]
                    .spacing(ui::tokens::SP3)
                    .height(Length::Fill),
                );
            if let Some(bar) = draft_bar(pane, look) {
                content = content.push(bar);
            }
        }
        (None, Some(error)) => {
            content = content.push(ui::error_block(
                look,
                "This pull request didn't open",
                error.clone(),
                None,
                vec![ui::btn(look, Kind::Default, "Connected accounts")
                    .on_press(Msg::ToggleSettings)
                    .into()],
            ));
        }
        (None, None) => content = content.push(ui::loading(look, LOADING_DETAIL)),
    }
    ui::page_fixed(content)
}

/// The question asked before anything is posted. It names the pull request and shows the text, never an id.
pub(super) fn confirm_dialog(state: &DeliveryState, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    let pane = state.detail.as_ref()?;
    let view = pane.view.as_ref()?;
    let (title, label, lines) = match pane.confirm.as_ref()? {
        Confirm::Submit(vote) => {
            let mut lines = vec![view.title.clone()];
            lines.extend(pane.drafts.iter().map(|draft| {
                let place = match &draft.target {
                    Target::Overall => "Overall comment".to_string(),
                    Target::Line(anchor) => format!("{}:{}", anchor.path, anchor.line),
                    Target::Reply(_) => "Reply to a thread".to_string(),
                };
                format!("{place}: {}", ui::fit_text(&draft.text, 240))
            }));
            (
                format!("{} for PR #{}?", vote_label(*vote), view.number),
                vote_label(*vote).to_string(),
                lines,
            )
        }
        Confirm::Resolve(id) => {
            let thread = view.threads.iter().find(|thread| thread.id == *id)?;
            let first = thread
                .comments
                .first()
                .map(|comment| format!("{}: {}", comment.author, comment.text))
                .unwrap_or_default();
            (
                format!("Resolve a thread on PR #{}?", view.number),
                "Resolve thread".to_string(),
                vec![thread.heading.clone(), ui::fit_text(&first, 240)],
            )
        }
        Confirm::Rerun(id) => {
            let name = view
                .pipelines
                .iter()
                .find(|(pipeline, _, _)| pipeline == id)
                .map(|(_, name, _)| name.clone())
                .unwrap_or_default();
            (
                format!("Run {name} again?"),
                "Run it again".to_string(),
                vec![view.title.clone()],
            )
        }
    };
    let mut body = column![].spacing(ui::tokens::SP2);
    for line in lines.into_iter().take(8) {
        body = body.push(ui::t(&look, Role::Body, line));
    }
    let actions = vec![
        ui::btn(&look, Kind::Default, "Cancel")
            .on_press(act(Rm::Cancel))
            .into(),
        ui::btn(&look, Kind::Primary, label)
            .on_press(act(Rm::Confirm))
            .into(),
    ];
    Some(ui::dialog_layer(
        &look,
        ui::dialog_frame(&look, title, body.into(), actions),
    ))
}
