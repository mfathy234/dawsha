//! The Delivery layout: the pull requests of the signed-in providers with their pipeline, reviewers and new comments, the
//! merge-when-green gate, the assigned work items, and the Clean up worktrees entry. Its rules are in `delivery_ui`.

use super::dialogs::modal;
use super::widgets::{bold, control, primary};
use super::worktrees::{cleanup_ask, cleanup_dialog};
use crate::app::Msg;
use crate::delivery_detail::{CheckLine, DetailPane, DetailView, LOADING_DETAIL};
use crate::delivery_ui::{self as ui, DeliveryMsg as Dm, DeliveryState, ItemAgent, ItemRow, PrRow};
use crate::theme::Palette;
use dawsha_devops::model::PipelineStatus;
use iced::widget::{button, column, container, row, scrollable, text, Column, Space};
use iced::{Element, Length, Padding};

/// The width of the Pipeline and Target columns in pixels.
const NARROW: f32 = 130.0;
/// The width of the action column in pixels.
const ACTION: f32 = 170.0;

fn act(message: Dm) -> Msg {
    Msg::Delivery(message)
}

fn pipeline_color(status: PipelineStatus, p: Palette) -> iced::Color {
    match status {
        PipelineStatus::Failed => p.err,
        PipelineStatus::Passed => p.working,
        PipelineStatus::Running => p.needs,
        PipelineStatus::Unknown => p.text3,
    }
}

fn heading(project: String, p: Palette) -> Element<'static, Msg> {
    row![
        text("Delivery").size(16).font(bold()).color(p.text),
        text(project).size(12).color(p.text3).width(Length::Fill),
        button(text("Clean up worktrees").size(12))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(act(Dm::OpenCleanup)),
        button(text("Refresh").size(12))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(act(Dm::Refresh)),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .into()
}

fn notice(state: &DeliveryState, p: Palette) -> Element<'_, Msg> {
    let message = ui::notice_text(state.loading, !state.prs.is_empty(), state.error.as_deref())
        .or_else(|| state.notice.clone());
    match message {
        Some(message) => text(message)
            .size(12)
            .color(if state.error.is_some() {
                p.err
            } else {
                p.text2
            })
            .into(),
        None => Space::new().height(Length::Fixed(0.0)).into(),
    }
}

fn section<'a>(title: &'a str, body: Element<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    column![text(title).size(13).font(bold()).color(p.text), body]
        .spacing(8)
        .into()
}

fn header_cell(label: &'static str, p: Palette, width: Length) -> Element<'static, Msg> {
    text(label).size(11).color(p.text3).width(width).into()
}

fn table_header(p: Palette) -> Element<'static, Msg> {
    row![
        header_cell("Pull request", p, Length::Fill),
        header_cell("Target", p, Length::Fixed(NARROW)),
        header_cell("Pipeline", p, Length::Fixed(NARROW)),
        header_cell("Reviewers", p, Length::FillPortion(2)),
        header_cell("New comments", p, Length::Fixed(NARROW)),
        header_cell("", p, Length::Fixed(ACTION)),
    ]
    .spacing(10)
    .into()
}

fn pr_action(
    state: &DeliveryState,
    index: usize,
    row: &PrRow,
    p: Palette,
) -> Element<'static, Msg> {
    if !ui::can_merge(row) {
        return Space::new().width(Length::Fixed(ACTION)).into();
    }
    let armed = state
        .armed
        .as_ref()
        .is_some_and(|armed| armed.number == row.number && armed.folder == row.folder);
    let label = if armed {
        format!("Merge armed #{}", row.number)
    } else {
        "Merge when green".to_string()
    };
    button(text(label).size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((!state.merging).then(|| {
            act(if armed {
                Dm::DisarmMerge
            } else {
                Dm::AskMerge(index)
            })
        }))
        .into()
}

fn pr_line(state: &DeliveryState, index: usize, row: &PrRow, p: Palette) -> Element<'static, Msg> {
    let title = button(
        column![
            text(row.title.clone()).size(13).font(bold()).color(p.text),
            text(row.source.clone()).size(11).color(p.text3),
        ]
        .width(Length::Fill),
    )
    .padding(0)
    .style(button::text)
    .width(Length::Fill)
    .on_press(act(Dm::OpenDetail(index)));
    let pipeline = text(ui::pipeline_text(row.pipeline))
        .size(12)
        .color(pipeline_color(row.pipeline, p))
        .width(Length::Fixed(NARROW));
    row![
        title,
        text(row.target.clone())
            .size(12)
            .color(p.text2)
            .width(Length::Fixed(NARROW)),
        pipeline,
        text(row.reviewers.clone())
            .size(12)
            .color(p.text2)
            .width(Length::FillPortion(2)),
        text(row.new_comments.to_string())
            .size(12)
            .color(p.text2)
            .width(Length::Fixed(NARROW)),
        pr_action(state, index, row, p),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .into()
}

fn pulls_body(state: &DeliveryState, p: Palette) -> Element<'_, Msg> {
    if state.prs.is_empty() {
        let message = if state.loading {
            ui::LOADING_TEXT
        } else {
            ui::NO_PULL_REQUESTS
        };
        return text(message).size(12).color(p.text2).into();
    }
    let lines: Vec<Element<'_, Msg>> = state
        .prs
        .iter()
        .enumerate()
        .map(|(index, row)| pr_line(state, index, row, p))
        .collect();
    column![table_header(p), Column::with_children(lines).spacing(10)]
        .spacing(10)
        .into()
}

const ITEM_START_LABEL: &str = "Start session";

fn item_line(index: usize, row: &ItemRow, p: Palette) -> Element<'static, Msg> {
    row![
        column![
            text(row.title.clone()).size(13).color(p.text),
            text(row.source.clone()).size(11).color(p.text3),
        ]
        .width(Length::Fill),
        text(row.state.clone()).size(12).color(p.text2),
        button(text(ITEM_START_LABEL).size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(act(Dm::StartItem(index))),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .into()
}

fn items_body(state: &DeliveryState, p: Palette) -> Element<'_, Msg> {
    if state.items.is_empty() {
        return text(ui::NO_WORK_ITEMS).size(12).color(p.text2).into();
    }
    Column::with_children(
        state
            .items
            .iter()
            .enumerate()
            .map(|(index, row)| item_line(index, row, p)),
    )
    .spacing(10)
    .into()
}

/// The Delivery page: heading, the line of the last read, the pull requests and the assigned work items.
pub(super) fn delivery_view(
    state: &DeliveryState,
    project: String,
    p: Palette,
) -> Element<'_, Msg> {
    if let Some(pane) = state.detail.as_ref() {
        return detail_page(pane, p);
    }
    let page = column![
        heading(project, p),
        notice(state, p),
        section("Your pull requests", pulls_body(state, p), p),
        section("Assigned work items", items_body(state, p), p),
    ]
    .spacing(18);
    container(scrollable(page).height(Length::Fill).spacing(10.0))
        .padding(Padding::from([14.0, 18.0]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn merge_dialog(state: &DeliveryState, p: Palette) -> Option<Element<'static, Msg>> {
    let ask = state.ask.as_ref()?;
    let card = column![
        text(ask.title.clone()).size(16).font(bold()).color(p.text),
        text(ask.body.clone()).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(Dm::CancelAsk)),
            button(text(ask.confirm_label.clone()).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| primary(p, status))
                .on_press(act(Dm::ConfirmMerge)),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    Some(modal(card, p))
}

fn agent_choice_button(
    label: &'static str,
    agent: ItemAgent,
    launcher: usize,
    selected: usize,
    p: Palette,
) -> Element<'static, Msg> {
    let button = button(text(label).size(13).font(bold())).padding(Padding::from([6.0, 12.0]));
    if launcher == selected {
        button
            .style(move |_, status| primary(p, status))
            .on_press(act(Dm::ChooseItemAgent(agent)))
            .into()
    } else {
        button
            .style(move |_, status| control(p, status, false))
            .on_press(act(Dm::ChooseItemAgent(agent)))
            .into()
    }
}

fn item_agent_dialog(state: &DeliveryState, p: Palette) -> Option<Element<'static, Msg>> {
    let choice = state.item_choice.as_ref()?;
    let prompt = scrollable(text(choice.prompt.clone()).size(11).color(p.text2))
        .height(Length::Fixed(190.0));
    let card = column![
        text(choice.title.clone())
            .size(16)
            .font(bold())
            .color(p.text),
        text("The agent you select will receive this prompt.")
            .size(13)
            .color(p.text2),
        prompt,
        row![
            agent_choice_button("Claude Code", ItemAgent::Claude, 1, choice.launcher, p),
            agent_choice_button("Codex", ItemAgent::Codex, 2, choice.launcher, p),
            agent_choice_button("Antigravity", ItemAgent::Antigravity, 3, choice.launcher, p),
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([6.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(Dm::CancelItemAgent)),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(560.0));
    Some(modal(card, p))
}

/// The dialogs the Delivery layout stacks over the window: the merge confirm, and the cleanup dialog with its own confirm.
pub(super) fn delivery_dialogs(
    state: &DeliveryState,
    now: i64,
    p: Palette,
) -> Vec<Element<'_, Msg>> {
    let mut layers: Vec<Element<'_, Msg>> = Vec::new();
    if let Some(cleanup) = state.cleanup.as_ref() {
        layers.push(cleanup_dialog(cleanup, now, p));
        if let Some(ask) = cleanup.ask.as_ref() {
            layers.push(cleanup_ask(ask, p));
        }
    }
    if let Some(merge) = merge_dialog(state, p) {
        layers.push(merge);
    }
    if let Some(choice) = item_agent_dialog(state, p) {
        layers.push(choice);
    }
    layers
}

fn detail_section(
    title: &'static str,
    body: Element<'static, Msg>,
    p: Palette,
) -> Element<'static, Msg> {
    section(title, body, p)
}

fn description_body(view: &DetailView, p: Palette) -> Element<'static, Msg> {
    let words = if view.description.trim().is_empty() {
        "No description.".to_string()
    } else {
        view.description.clone()
    };
    text(words).size(12).color(p.text2).into()
}

fn check_line(check: &CheckLine, p: Palette) -> Element<'static, Msg> {
    row![
        text(check.name.clone())
            .size(12)
            .color(p.text)
            .width(Length::Fill),
        text(ui::pipeline_text(check.status))
            .size(12)
            .color(pipeline_color(check.status, p)),
    ]
    .spacing(10)
    .into()
}

fn checks_body(view: &DetailView, p: Palette) -> Element<'static, Msg> {
    if view.checks.is_empty() {
        return text("No checks have run.").size(12).color(p.text2).into();
    }
    Column::with_children(view.checks.iter().map(|check| check_line(check, p)))
        .spacing(8)
        .into()
}

fn comment_block(author: &str, date: &str, body: &str, p: Palette) -> Element<'static, Msg> {
    column![
        row![
            text(author.to_string()).size(12).font(bold()).color(p.text),
            text(date.to_string()).size(11).color(p.text3),
        ]
        .spacing(8),
        text(body.to_string()).size(12).color(p.text2),
    ]
    .spacing(3)
    .into()
}

fn thread_block(thread: &crate::delivery_detail::ThreadBlock, p: Palette) -> Element<'static, Msg> {
    let state = if thread.resolved { ", resolved" } else { "" };
    let mut parts: Vec<Element<'static, Msg>> = vec![text(format!("{}{state}", thread.heading))
        .size(12)
        .color(p.text3)
        .into()];
    parts.extend(
        thread
            .comments
            .iter()
            .map(|comment| comment_block(&comment.author, &comment.date, &comment.text, p)),
    );
    Column::with_children(parts).spacing(8).into()
}

fn conversation_body(view: &DetailView, p: Palette) -> Element<'static, Msg> {
    if view.threads.is_empty() {
        return text("No comments yet.").size(12).color(p.text2).into();
    }
    Column::with_children(view.threads.iter().map(|thread| thread_block(thread, p)))
        .spacing(14)
        .into()
}

fn detail_body(view: &DetailView, p: Palette) -> Element<'static, Msg> {
    let mut parts: Vec<Element<'static, Msg>> = vec![
        text(view.title.clone())
            .size(16)
            .font(bold())
            .color(p.text)
            .into(),
        text(view.byline.clone()).size(12).color(p.text2).into(),
        row![
            text(view.pipeline.clone())
                .size(12)
                .color(pipeline_color(view.pipeline_status, p)),
            text(view.reviewers.clone()).size(12).color(p.text2),
        ]
        .spacing(14)
        .into(),
    ];
    parts.extend(
        view.notices
            .iter()
            .map(|notice| text(notice.clone()).size(12).color(p.text3).into()),
    );
    parts.push(detail_section("Description", description_body(view, p), p));
    parts.push(detail_section("Checks", checks_body(view, p), p));
    parts.push(detail_section("Comments", conversation_body(view, p), p));
    Column::with_children(parts).spacing(18).into()
}

/// The pull request detail page a row opens: read only, with a way back to the list.
fn detail_page(pane: &DetailPane, p: Palette) -> Element<'_, Msg> {
    let back = button(text("Back to pull requests").size(12))
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| control(p, status, false))
        .on_press(act(Dm::CloseDetail));
    let body: Element<'static, Msg> = match (&pane.view, &pane.error) {
        (Some(view), _) => detail_body(view, p),
        (None, Some(error)) => text(error.clone()).size(12).color(p.err).into(),
        (None, None) => text(LOADING_DETAIL).size(12).color(p.text2).into(),
    };
    let page = column![back, body].spacing(14);
    container(scrollable(page).height(Length::Fill).spacing(10.0))
        .padding(Padding::from([14.0, 18.0]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
