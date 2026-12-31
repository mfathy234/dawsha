//! The pull request review page: the header with its votes, the changed files, the conversation and the diff with
//! comment boxes where they belong, and the bar of drafts waiting to be sent.

use super::delivery_review_body::Page;
use crate::app::Msg;
use crate::delivery_detail::{DetailPane, DetailView};
use crate::delivery_review::{vote_label, Confirm, ReviewMsg as Rm, Target, SCROLL_ID};
use crate::delivery_ui::{DeliveryMsg as Dm, DeliveryState};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::model::{PipelineStatus, ProviderKind, ReviewVote};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};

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

/// Below this width the session button says less, so the votes keep their room.
const NARROW: f32 = 760.0;
/// Below this width the actions take a line under the way back.
const STACKED: f32 = 840.0;
const NARROW_FILES_WIDTH: f32 = 230.0;

fn head_row(pane: &DetailPane, look: &Look, width: f32, session: bool) -> Element<'static, Msg> {
    let narrow = width < NARROW;
    let stacked = width < STACKED;
    let back = if pane.from_board { "Board" } else { "Reviews" };
    let way_back = ui::btn(look, Kind::Ghost, back)
        .icon(ui::icons::CHEVRON_LEFT)
        .on_press(delivery(Dm::CloseDetail));
    let (above, mut bar) = if stacked {
        (Some(way_back), row![])
    } else {
        (None, row![way_back, Space::new().width(Length::Fill)])
    };
    bar = bar
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    if pane.view.is_some() {
        let idle = !pane.action_busy;
        bar = bar
            .push(
                ui::btn(
                    look,
                    Kind::Ghost,
                    if session {
                        "Go to session"
                    } else if narrow {
                        "Start a session"
                    } else {
                        "Start a session on this"
                    },
                )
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
    match above {
        Some(way_back) => column![way_back, bar.wrap()]
            .spacing(ui::tokens::SP1)
            .into(),
        None => bar.into(),
    }
}

fn header(
    pane: &DetailPane,
    view: &DetailView,
    look: &Look,
    width: f32,
    session: bool,
) -> Element<'static, Msg> {
    let place = match pane.provider {
        Some(ProviderKind::Azure) => "Azure DevOps",
        _ => "GitHub",
    };
    let author = view
        .byline
        .split(" wants to merge ")
        .next()
        .unwrap_or("Someone")
        .to_string();
    let failed = view.pipeline_status == PipelineStatus::Failed;
    let ink = if failed { Ink::Danger } else { Ink::Text2 };
    let mut status = row![ui::line(look, Role::Body, ink, view.pipeline.clone())]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if !view.reviewers.is_empty() {
        status = status
            .push(ui::line(look, Role::Body, Ink::Text3, "·"))
            .push(ui::fill_line(
                look,
                Role::Body,
                Ink::Text2,
                view.reviewers.clone(),
            ));
    }
    let mut lines = column![
        ui::review_title(look, &view.title),
        ui::merge_line(
            look,
            &author,
            &view.branch,
            &view.target,
            &format!("#{} on {place}", view.number),
        ),
        status,
    ]
    .spacing(6);
    for notice in view.notices.iter().chain(&pane.action_notice) {
        lines = lines.push(ui::line(look, Role::Secondary, Ink::Text3, notice.clone()));
    }
    // The title stands a little inside the back button, which has its own padding.
    let lines = container(lines).padding(Padding {
        left: ui::tokens::SP1,
        ..Padding::ZERO
    });
    container(column![head_row(pane, look, width, session), lines].spacing(6))
        .padding(Padding {
            top: ui::tokens::SP3,
            right: ui::tokens::SP6,
            bottom: ui::tokens::SP4,
            left: ui::tokens::SP5,
        })
        .into()
}

/// The header's first line alone, where it stands on the loaded page.
fn top_line(pane: &DetailPane, look: &Look, session: bool) -> Element<'static, Msg> {
    container(head_row(pane, look, f32::INFINITY, session))
        .padding(Padding {
            top: ui::tokens::SP3,
            right: ui::tokens::SP6,
            bottom: ui::tokens::SP3,
            left: ui::tokens::SP5,
        })
        .into()
}

/// The open threads with a comment on this file.
fn comments_on(view: &DetailView, path: &str) -> usize {
    view.threads
        .iter()
        .filter(|thread| {
            !thread.resolved
                && thread
                    .anchor
                    .as_ref()
                    .is_some_and(|anchor| anchor.path == path)
        })
        .count()
}

fn files(view: &DetailView, selected: &str, look: &Look, width: f32) -> Element<'static, Msg> {
    let count = view.files.len();
    let title = match count {
        0 => "No files changed".to_string(),
        1 => "1 file changed".to_string(),
        _ => format!("{count} files changed"),
    };
    let mut list = column![
        container(ui::line(look, Role::Secondary, Ink::Text3, title))
            .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]))
    ]
    .spacing(ui::tokens::SP_H);
    for file in &view.files {
        list = list.push(ui::review_file_row(
            look,
            &file.path,
            comments_on(view, &file.path),
            file.added,
            file.removed,
            file.path == selected,
            act(Rm::SelectFile(file.path.clone())),
        ));
    }
    container(ui::scroll(look, list))
        .width(Length::Fixed(width))
        .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP2]))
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
    let bar = row![
        one_line(look, Role::Label, Ink::Text, words),
        ui::btn(look, Kind::Ghost, "Submit review")
            .on_press_maybe(idle.then(|| act(Rm::AskSubmit(ReviewVote::Comment)))),
        ui::btn(look, Kind::Primary, "Approve")
            .on_press_maybe(idle.then(|| act(Rm::AskSubmit(ReviewVote::Approve)))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    Some(column![ui::seam(look), ui::surface_band(look, bar)].into())
}

/// The files beside the conversation and the diff, with the drafts waiting under them.
fn body<'a>(
    pane: &'a DetailPane,
    view: &'a DetailView,
    page: &Page<'a>,
    look: Look,
    width: f32,
    models: &crate::model_list::Catalog,
) -> Element<'a, Msg> {
    let main = if page.guide_step.is_some() {
        column![page.diff()]
    } else {
        column![page.conversation(), ui::seam(&look), page.diff()]
    };
    let mut right = column![ui::scroll_named(&look, SCROLL_ID, main)];
    if let Some(bar) = draft_bar(pane, &look) {
        right = right.push(bar);
    }
    let left_files = files(
        view,
        &pane.selected,
        &look,
        if width < NARROW {
            NARROW_FILES_WIDTH
        } else {
            FILES_WIDTH
        },
    );
    let mut left_column = column![].spacing(ui::tokens::SP2);
    if let Some(action) =
        super::delivery_guide::write_action(&page.state.guide, view, models, &look)
    {
        left_column = left_column.push(action);
    }
    if let Some(status) = super::delivery_guide::status(&page.state.guide, models, &look) {
        left_column = left_column.push(status);
    }
    let left = super::delivery_guide::panel(
        &page.state.guide,
        view,
        models,
        &look,
        if width < NARROW {
            NARROW_FILES_WIDTH
        } else {
            FILES_WIDTH
        },
        left_column.push(left_files).into(),
    );
    if width < 620.0 {
        column![
            container(left).width(Length::Fill),
            ui::seam(&look),
            right.width(Length::Fill),
        ]
        .height(Length::Fill)
        .into()
    } else {
        row![left, ui::seam_v(&look), right.width(Length::Fill),]
            .height(Length::Fill)
            .into()
    }
}

/// The review page of the open pull request.
pub(super) fn page<'a>(
    state: &'a DeliveryState,
    pane: &'a DetailPane,
    look: &Look,
    session: bool,
    models: &crate::model_list::Catalog,
) -> Element<'a, Msg> {
    let content: Element<'a, Msg> = match (&pane.view, &pane.error) {
        (Some(view), _) => {
            let page = Page {
                pane,
                view,
                state,
                look: *look,
                guide_step: state
                    .guide
                    .shown
                    .then(|| state.guide.saved.as_ref()?.steps.get(state.guide.step))
                    .flatten(),
            };
            let look = *look;
            responsive(move |size| {
                column![
                    header(pane, view, &look, size.width, session),
                    ui::seam(&look),
                    body(pane, view, &page, look, size.width, models),
                ]
                .into()
            })
            .into()
        }
        (None, Some(error)) => {
            let mut actions = vec![
                ui::btn(look, Kind::Primary, "Try again")
                    .on_press(act(Rm::Retry))
                    .into(),
                ui::btn(look, Kind::Default, "Connected accounts")
                    .on_press(Msg::OpenConnectedAccounts)
                    .into(),
            ];
            if pane.url.starts_with("https://") {
                actions.push(
                    ui::btn(look, Kind::Default, "Open in browser")
                        .on_press(act(Rm::OpenInBrowser))
                        .into(),
                );
            }
            let failed = ui::error_block(
                look,
                "This pull request didn't open",
                error.clone(),
                None,
                actions,
            );
            column![
                top_line(pane, look, session),
                container(container(failed).max_width(560.0))
                    .center_x(Length::Fill)
                    .padding(Padding {
                        top: 96.0,
                        ..Padding::ZERO
                    }),
            ]
            .into()
        }
        (None, None) => column![top_line(pane, look, session), ui::review_skeleton(look),].into(),
    };
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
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
