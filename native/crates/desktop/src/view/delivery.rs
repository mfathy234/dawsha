//! Pull requests, assigned work items, merge confirmation and pull request details.

use super::delivery_pr_tool;
use super::delivery_review;
use super::worktrees::{cleanup_ask, cleanup_dialog};
use crate::app::Msg;
use crate::delivery_ui::{
    self as delivery, DeliveryMsg as Dm, DeliveryState, ItemAgent, ItemRow, PrRow,
};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Tone};
use dawsha_devops::model::PipelineStatus;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

pub(super) fn act(message: Dm) -> Msg {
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

fn actions(look: &Look) -> Element<'static, Msg> {
    row![
        ui::btn(look, Kind::Default, "Pull request").on_press(act(Dm::OpenPrTool)),
        ui::btn(look, Kind::Default, "Clean up worktrees").on_press(act(Dm::OpenCleanup)),
        ui::btn(look, Kind::Default, "Refresh pull requests").on_press(act(Dm::Refresh)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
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

/// The Pull requests page of `folder`; `session` says the pull request under review already has a session.
pub fn delivery_view<'a>(
    state: &'a DeliveryState,
    folder: &str,
    p: Palette,
    session: bool,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    if state.pr_tool.open {
        return delivery_pr_tool::page(state, folder, &look);
    }
    if let Some(pane) = state.detail.as_ref() {
        return delivery_review::page(state, pane, &look, session);
    }
    ui::page(&look, delivery_body(state, &look))
}

/// The pull request lists as they sit under the Work page's Pull requests tab.
pub(super) fn delivery_body<'a>(state: &'a DeliveryState, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    let mut content = column![actions(&look)].spacing(ui::tokens::SP4);
    if let Some(message) = notice(state, &look) {
        content = content.push(message);
    }
    content
        .push(section(
            "Your pull requests",
            pulls_body(state, look),
            &look,
        ))
        .push(section(
            "Assigned work items",
            items_body(state, look),
            &look,
        ))
        .into()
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
    .spacing(ui::tokens::SP2);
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

fn pr_agent_dialog(state: &DeliveryState, look: &Look) -> Option<Element<'static, Msg>> {
    let choice = state.pr_choice.as_ref()?;
    let choices = row![
        ui::btn(
            look,
            if choice.launcher == 1 {
                Kind::Primary
            } else {
                Kind::Default
            },
            "Claude Code"
        )
        .on_press(act(Dm::ChoosePrAgent(ItemAgent::Claude))),
        ui::btn(
            look,
            if choice.launcher == 2 {
                Kind::Primary
            } else {
                Kind::Default
            },
            "Codex"
        )
        .on_press(act(Dm::ChoosePrAgent(ItemAgent::Codex))),
        ui::btn(
            look,
            if choice.launcher == 3 {
                Kind::Primary
            } else {
                Kind::Default
            },
            "Antigravity"
        )
        .on_press(act(Dm::ChoosePrAgent(ItemAgent::Antigravity))),
        ui::btn(look, Kind::Default, "Cancel").on_press(act(Dm::CancelPrAgent)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    let content = column![
        ui::t(look, Role::DialogTitle, choice.title.clone()),
        ui::t(
            look,
            Role::Body,
            "The selected agent will receive this prompt and open a pull request worktree."
        ),
        ui::card(look, ui::t(look, Role::MonoSm, choice.prompt.clone())),
        choices,
    ]
    .spacing(ui::tokens::SP3);
    Some(ui::modal(
        look,
        Space::new(),
        content,
        act(Dm::CancelPrAgent),
    ))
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
    if let Some(dialog) = pr_agent_dialog(state, &look) {
        layers.push(dialog);
    }
    if let Some(dialog) = delivery_review::confirm_dialog(state, p) {
        layers.push(dialog);
    }
    layers
}
