//! Pull requests, assigned work items, merge confirmation and pull request details.

use super::worktrees::{cleanup_ask, cleanup_dialog};
use crate::app::Msg;
use crate::delivery_detail::{CheckLine, DetailPane, DetailView, LOADING_DETAIL};
use crate::delivery_ui::{
    self as delivery, DeliveryMsg as Dm, DeliveryState, ItemAgent, ItemRow, PrRow,
};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Tone};
use dawsha_devops::model::PipelineStatus;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

fn act(message: Dm) -> Msg {
    Msg::Delivery(message)
}

fn status_tone(status: PipelineStatus) -> Tone {
    match status {
        PipelineStatus::Failed => Tone::Error,
        PipelineStatus::Passed => Tone::Done,
        PipelineStatus::Running => Tone::Needs,
        PipelineStatus::Unknown => Tone::Muted,
    }
}

fn heading(project: String, look: &Look) -> Element<'static, Msg> {
    row![
        ui::t(look, Role::PageTitle, "Delivery"),
        ui::t(look, Role::Secondary, project).width(Length::Fill),
        ui::btn(look, Kind::Default, "Clean up worktrees").on_press(act(Dm::OpenCleanup)),
        ui::btn(look, Kind::Default, "Refresh pull requests").on_press(act(Dm::Refresh)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .wrap()
    .into()
}

fn notice(state: &DeliveryState, look: &Look) -> Option<Element<'static, Msg>> {
    let message =
        delivery::notice_text(state.loading, !state.prs.is_empty(), state.error.as_deref())
            .or_else(|| state.notice.clone())?;
    let severity = if state.error.is_some() {
        ui::Severity::Error
    } else {
        ui::Severity::Info
    };
    Some(ui::callout(look, severity, message, None))
}

fn section<'a>(title: &'a str, body: Element<'a, Msg>, look: &Look) -> Element<'a, Msg> {
    ui::card_headed(look, title, vec![], body).into()
}

fn pr_action(
    state: &DeliveryState,
    index: usize,
    item: &PrRow,
    look: &Look,
) -> Element<'static, Msg> {
    if !delivery::can_merge(item) {
        return Space::new().width(Length::Shrink).into();
    }
    let armed = state
        .armed
        .as_ref()
        .is_some_and(|value| value.number == item.number && value.folder == item.folder);
    let label = if armed {
        format!("Merge armed #{}", item.number)
    } else {
        "Merge when green".to_string()
    };
    ui::btn(look, Kind::Default, label)
        .on_press_maybe((!state.merging).then(|| {
            act(if armed {
                Dm::DisarmMerge
            } else {
                Dm::AskMerge(index)
            })
        }))
        .into()
}

fn pr_line(
    state: &DeliveryState,
    index: usize,
    item: &PrRow,
    look: &Look,
) -> Element<'static, Msg> {
    let pipeline = ui::chip(
        look,
        status_tone(item.pipeline),
        delivery::pipeline_text(item.pipeline),
    );
    row![
        ui::list_row(look, item.title.clone())
            .secondary(item.source.clone())
            .on_press(act(Dm::OpenDetail(index))),
        ui::t(look, Role::MonoSm, item.target.clone()).width(Length::Fixed(100.0)),
        pipeline,
        ui::t(look, Role::Secondary, item.reviewers.clone()).width(Length::Fill),
        ui::t(look, Role::MonoSm, item.new_comments.to_string()),
        pr_action(state, index, item, look),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .into()
}

fn pulls_body(state: &DeliveryState, look: Look) -> Element<'static, Msg> {
    if state.prs.is_empty() {
        return ui::empty_line(
            &look,
            if state.loading {
                delivery::LOADING_TEXT
            } else {
                delivery::NO_PULL_REQUESTS
            },
        );
    }
    let mut list = column![].spacing(ui::tokens::SP2);
    for (index, item) in state.prs.iter().enumerate() {
        list = list.push(pr_line(state, index, item, &look));
    }
    list.into()
}

fn item_line(index: usize, item: &ItemRow, look: &Look) -> Element<'static, Msg> {
    ui::list_row(look, item.title.clone())
        .secondary(item.source.clone())
        .meta(item.state.clone())
        .trailing(ui::btn(look, Kind::Default, "Start session").on_press(act(Dm::StartItem(index))))
        .into()
}

fn items_body(state: &DeliveryState, look: Look) -> Element<'static, Msg> {
    if state.items.is_empty() {
        return ui::empty_line(&look, delivery::NO_WORK_ITEMS);
    }
    let mut list = column![].spacing(ui::tokens::SP1);
    for (index, item) in state.items.iter().enumerate() {
        list = list.push(item_line(index, item, &look));
    }
    list.into()
}

/// The Delivery page: pull requests, assigned work items and refresh status.
pub(super) fn delivery_view(
    state: &DeliveryState,
    project: String,
    p: Palette,
) -> Element<'_, Msg> {
    let look = Look::new(p);
    if let Some(pane) = state.detail.as_ref() {
        return detail_page(pane, &look);
    }
    let mut content = column![heading(project, &look)].spacing(ui::tokens::SP4);
    if let Some(message) = notice(state, &look) {
        content = content.push(message);
    }
    content = content
        .push(section(
            "Your pull requests",
            pulls_body(state, look),
            &look,
        ))
        .push(section(
            "Assigned work items",
            items_body(state, look),
            &look,
        ));
    ui::page(&look, content)
}

fn merge_dialog(state: &DeliveryState, look: &Look) -> Option<Element<'static, Msg>> {
    let ask = state.ask.as_ref()?;
    let content = column![
        ui::t(look, Role::DialogTitle, ask.title.clone()),
        ui::t(look, Role::Body, ask.body.clone()),
        row![
            Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, "Cancel").on_press(act(Dm::CancelAsk)),
            ui::btn(look, Kind::Primary, ask.confirm_label.clone()).on_press(act(Dm::ConfirmMerge)),
        ]
        .spacing(ui::tokens::SP2)
        .wrap()
    ]
    .spacing(ui::tokens::SP3);
    Some(ui::modal(look, Space::new(), content, act(Dm::CancelAsk)))
}

fn item_agent_dialog(state: &DeliveryState, look: &Look) -> Option<Element<'static, Msg>> {
    let choice = state.item_choice.as_ref()?;
    let prompt = ui::card(look, ui::t(look, Role::MonoSm, choice.prompt.clone()));
    let choices = row![
        agent_choice("Claude Code", ItemAgent::Claude, 1, choice.launcher, look),
        agent_choice("Codex", ItemAgent::Codex, 2, choice.launcher, look),
        agent_choice(
            "Antigravity",
            ItemAgent::Antigravity,
            3,
            choice.launcher,
            look
        ),
        ui::btn(look, Kind::Default, "Cancel").on_press(act(Dm::CancelItemAgent)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    let content = column![
        ui::t(look, Role::DialogTitle, choice.title.clone()),
        ui::t(
            look,
            Role::Body,
            "The agent you select will receive this prompt."
        ),
        prompt,
        choices,
    ]
    .spacing(ui::tokens::SP3);
    Some(ui::modal(
        look,
        Space::new(),
        content,
        act(Dm::CancelItemAgent),
    ))
}

fn agent_choice(
    label: &'static str,
    agent: ItemAgent,
    launcher: usize,
    selected: usize,
    look: &Look,
) -> Element<'static, Msg> {
    ui::btn(
        look,
        if launcher == selected {
            Kind::Primary
        } else {
            Kind::Default
        },
        label,
    )
    .on_press(act(Dm::ChooseItemAgent(agent)))
    .into()
}

/// The dialogs stacked over the Delivery page.
pub(super) fn delivery_dialogs(
    state: &DeliveryState,
    now: i64,
    p: Palette,
) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let mut layers = Vec::new();
    if let Some(cleanup) = state.cleanup.as_ref() {
        layers.push(cleanup_dialog(cleanup, now, p));
        if let Some(ask) = cleanup.ask.as_ref() {
            layers.push(cleanup_ask(ask, p));
        }
    }
    if let Some(dialog) = merge_dialog(state, &look) {
        layers.push(dialog);
    }
    if let Some(dialog) = item_agent_dialog(state, &look) {
        layers.push(dialog);
    }
    layers
}

fn detail_section<'a>(title: &'a str, body: Element<'a, Msg>, look: &Look) -> Element<'a, Msg> {
    ui::card_headed(look, title, vec![], body).into()
}

fn description_body(view: &DetailView, look: &Look) -> Element<'static, Msg> {
    ui::t(
        look,
        Role::Body,
        if view.description.trim().is_empty() {
            "No description.".to_string()
        } else {
            view.description.clone()
        },
    )
    .into()
}

fn check_line(check: &CheckLine, look: &Look) -> Element<'static, Msg> {
    row![
        ui::t(look, Role::Body, check.name.clone()).width(Length::Fill),
        ui::chip(
            look,
            status_tone(check.status),
            delivery::pipeline_text(check.status)
        )
    ]
    .into()
}

fn checks_body(view: &DetailView, look: &Look) -> Element<'static, Msg> {
    if view.checks.is_empty() {
        return ui::empty_line(look, "No checks have run.");
    }
    let mut list = column![].spacing(ui::tokens::SP2);
    for check in &view.checks {
        list = list.push(check_line(check, look));
    }
    list.into()
}

fn comment_block(author: &str, date: &str, body: &str, look: &Look) -> Element<'static, Msg> {
    ui::card(
        look,
        column![
            row![
                ui::t(look, Role::Label, author.to_string()),
                ui::t(look, Role::Caption, date.to_string())
            ]
            .spacing(ui::tokens::SP2),
            ui::t(look, Role::Body, body.to_string()),
        ]
        .spacing(ui::tokens::SP1),
    )
    .into()
}

fn conversation_body(view: &DetailView, look: &Look) -> Element<'static, Msg> {
    if view.threads.is_empty() {
        return ui::empty_line(look, "No comments yet.");
    }
    let mut list = column![].spacing(ui::tokens::SP3);
    for thread in &view.threads {
        let state = if thread.resolved { ", resolved" } else { "" };
        let mut comments = column![ui::t(
            look,
            Role::Secondary,
            format!("{}{state}", thread.heading)
        )]
        .spacing(ui::tokens::SP2);
        for comment in &thread.comments {
            comments = comments.push(comment_block(
                &comment.author,
                &comment.date,
                &comment.text,
                look,
            ));
        }
        list = list.push(comments);
    }
    list.into()
}

fn detail_body(view: &DetailView, look: &Look) -> Element<'static, Msg> {
    let mut body = column![
        ui::t(look, Role::PageTitle, view.title.clone()),
        ui::t(look, Role::Secondary, view.byline.clone()),
        row![
            ui::chip(
                look,
                status_tone(view.pipeline_status),
                view.pipeline.clone()
            ),
            ui::t(look, Role::Secondary, view.reviewers.clone())
        ]
        .spacing(ui::tokens::SP3),
    ]
    .spacing(ui::tokens::SP2);
    for message in &view.notices {
        body = body.push(ui::callout(look, ui::Severity::Info, message.clone(), None));
    }
    body.push(detail_section(
        "Description",
        description_body(view, look),
        look,
    ))
    .push(detail_section("Checks", checks_body(view, look), look))
    .push(detail_section(
        "Comments",
        conversation_body(view, look),
        look,
    ))
    .into()
}

fn detail_page(pane: &DetailPane, look: &Look) -> Element<'static, Msg> {
    let body: Element<'static, Msg> = match (&pane.view, &pane.error) {
        (Some(view), _) => detail_body(view, look),
        (None, Some(error)) => ui::error_block(
            look,
            "Pull request details could not be loaded",
            error.clone(),
            None,
            vec![],
        ),
        (None, None) => ui::loading(look, LOADING_DETAIL),
    };
    ui::page(
        look,
        column![
            ui::btn(look, Kind::Default, "Back to pull requests").on_press(act(Dm::CloseDetail)),
            body
        ]
        .spacing(ui::tokens::SP4),
    )
}
