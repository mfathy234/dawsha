//! Pull requests, assigned work items, merge confirmation and pull request details.

use super::delivery_pr_tool;
use super::delivery_review;
use super::worktrees::{cleanup_ask, cleanup_dialog};
use crate::app::{starts_with_full_access, Msg};
use crate::delivery_ui::{
    self as delivery, item_launcher, DeliveryMsg as Dm, DeliveryState, ItemAgent, ItemRow, PrRow,
};
use crate::settings_start::FullAccess;
use crate::team_board_ui::Pending;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_devops::model::PipelineStatus;
use iced::widget::{column, container, responsive, row, Space};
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
        ui::btn(look, Kind::Default, "New pull request").on_press(act(Dm::OpenPrTool)),
        ui::btn(look, Kind::Default, "Clean up worktrees").on_press(act(Dm::OpenCleanup)),
        ui::btn(look, Kind::Default, "Refresh pull requests").on_press(act(Dm::Refresh)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .into()
}

fn notice(state: &DeliveryState, look: &Look) -> Option<Element<'static, Msg>> {
    let message = delivery::notice_text(false, !state.prs.is_empty(), state.error.as_deref())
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

/// The released table's fixed columns; the title and the reviewers share the rest.
const TARGET: f32 = 100.0;
const PIPELINE: f32 = 90.0;
const COMMENTS: f32 = 96.0;
const ACTION: f32 = 150.0;
/// Under this width a pull request takes two lines instead of a row of columns.
const TABLE_NARROWEST: f32 = 820.0;

fn pr_line(
    state: &DeliveryState,
    index: usize,
    item: &PrRow,
    look: &Look,
    wide: bool,
) -> Element<'static, Msg> {
    let title = ui::list_row(look, item.title.clone())
        .secondary(item.source.clone())
        .on_press(act(Dm::OpenDetail(index)));
    let pipeline = ui::chip(
        look,
        status_tone(item.pipeline),
        delivery::pipeline_text(item.pipeline),
    );
    let action = pr_action(state, index, item, look);
    if wide {
        return row![
            container(title).width(Length::FillPortion(3)),
            ui::t(look, Role::MonoSm, item.target.clone()).width(Length::Fixed(TARGET)),
            container(pipeline).width(Length::Fixed(PIPELINE)),
            ui::t(look, Role::Secondary, item.reviewers.clone()).width(Length::FillPortion(2)),
            ui::t(look, Role::MonoSm, item.new_comments.to_string()).width(Length::Fixed(COMMENTS)),
            container(action).align_right(Length::Fixed(ACTION)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center)
        .into();
    }
    let comments = match item.new_comments {
        0 => None,
        1 => Some("1 new comment".to_string()),
        n => Some(format!("{n} new comments")),
    };
    let mut facts = row![
        ui::line(look, Role::MonoSm, Ink::Text2, item.target.clone()),
        pipeline,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    for words in [Some(item.reviewers.clone()), comments]
        .into_iter()
        .flatten()
    {
        facts = facts.push(ui::line(look, Role::Secondary, Ink::Text2, words));
    }
    column![
        row![container(title).width(Length::Fill), action]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        container(facts.wrap()).padding(iced::Padding::from([0.0, ui::tokens::SP2])),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn pr_heads(look: &Look) -> Element<'static, Msg> {
    let head = |words: &'static str| ui::line(look, Role::Secondary, Ink::Text3, words);
    column![
        row![
            container(head("Pull request"))
                .padding(iced::Padding::from([0.0, ui::tokens::SP2]))
                .width(Length::FillPortion(3)),
            container(head("Target")).width(Length::Fixed(TARGET)),
            container(head("Pipeline")).width(Length::Fixed(PIPELINE)),
            container(head("Reviewers")).width(Length::FillPortion(2)),
            container(head("New comments")).width(Length::Fixed(COMMENTS)),
            Space::new().width(Length::Fixed(ACTION)),
        ]
        .spacing(ui::tokens::SP2),
        ui::seam(look),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn pulls_body<'a>(state: &'a DeliveryState, look: Look) -> Element<'a, Msg> {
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
    responsive(move |size| {
        let wide = size.width >= TABLE_NARROWEST;
        let mut list = column![].spacing(ui::tokens::SP2);
        if wide {
            list = list.push(pr_heads(&look));
        }
        for (index, item) in state.prs.iter().enumerate() {
            list = list.push(pr_line(state, index, item, &look, wide));
        }
        list.into()
    })
    .height(Length::Shrink)
    .into()
}

fn item_line(index: usize, item: &ItemRow, look: &Look) -> Element<'static, Msg> {
    ui::list_row(look, item.title.clone())
        .secondary(item.source.clone())
        .meta(item.state.clone())
        .trailing(ui::btn(look, Kind::Default, "Start session").on_press(act(Dm::StartItem(index))))
        .into()
}

/// The sources still being read, by name; None when the lists are all in.
fn coming(state: &DeliveryState) -> Option<String> {
    if state.planning {
        return Some("Looking for your projects…".to_string());
    }
    let names: Vec<&str> = state
        .sources
        .iter()
        .filter(|source| {
            state.pending.iter().any(|pending| match pending {
                Pending::Pulls(id) => *id == source.id,
                Pending::Items(group) => *group == source.group,
                Pending::Detail(..) => false,
            })
        })
        .map(|source| source.name.as_str())
        .collect();
    (!names.is_empty()).then(|| format!("Reading {}…", names.join(", ")))
}

fn items_body(state: &DeliveryState, look: Look) -> Element<'static, Msg> {
    if state.items.is_empty() && state.loading {
        return ui::skeleton(&look, Length::Fill, 14.0);
    }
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
    if let Some(label) = coming(state) {
        content = content.push(ui::loading(&look, label));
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
    let dialog = ui::dialog_frame(
        look,
        ask.title.clone(),
        ui::t(look, Role::Body, ask.body.clone()).into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(act(Dm::CancelAsk))
                .into(),
            ui::btn(look, Kind::Primary, ask.confirm_label.clone())
                .on_press(act(Dm::ConfirmMerge))
                .into(),
        ],
    );
    Some(ui::modal(look, Space::new(), dialog, act(Dm::CancelAsk)))
}

fn item_agent_dialog(
    state: &DeliveryState,
    access: FullAccess,
    look: &Look,
) -> Option<Element<'static, Msg>> {
    let choice = state.item_choice.as_ref()?;
    let choices = row![
        agent_choice(ItemAgent::Claude, access, choice.launcher, look)
            .on_press(act(Dm::ChooseItemAgent(ItemAgent::Claude))),
        agent_choice(ItemAgent::Codex, access, choice.launcher, look)
            .on_press(act(Dm::ChooseItemAgent(ItemAgent::Codex))),
        agent_choice(ItemAgent::Antigravity, access, choice.launcher, look)
            .on_press(act(Dm::ChooseItemAgent(ItemAgent::Antigravity))),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    let body = column![
        ui::t(
            look,
            Role::Body,
            "The agent you select will receive this prompt."
        ),
        ui::tile(
            look,
            ui::Tile::Well,
            ui::t(look, Role::MonoSm, choice.prompt.clone())
        )
        .width(Length::Fill),
        choices,
    ]
    .spacing(ui::tokens::SP3);
    let dialog = ui::dialog_frame(
        look,
        choice.title.clone(),
        body.into(),
        vec![ui::btn(look, Kind::Default, "Cancel")
            .on_press(act(Dm::CancelItemAgent))
            .into()],
    );
    Some(ui::modal(
        look,
        Space::new(),
        dialog,
        act(Dm::CancelItemAgent),
    ))
}

/// A button that starts `agent`, saying when it starts without its permission questions.
fn agent_choice(
    agent: ItemAgent,
    access: FullAccess,
    selected: usize,
    look: &Look,
) -> ui::Btn<'static, Msg> {
    let launcher = item_launcher(agent);
    let name = match agent {
        ItemAgent::Claude => "Claude Code",
        ItemAgent::Codex => "Codex",
        ItemAgent::Antigravity => "Antigravity",
    };
    let note = if starts_with_full_access(access, launcher) {
        " (full access)"
    } else {
        ""
    };
    let kind = if launcher == selected {
        Kind::Primary
    } else {
        Kind::Default
    };
    ui::btn(look, kind, format!("{name}{note}"))
}

fn pr_agent_dialog(
    state: &DeliveryState,
    access: FullAccess,
    look: &Look,
) -> Option<Element<'static, Msg>> {
    let choice = state.pr_choice.as_ref()?;
    let choices = row![
        agent_choice(ItemAgent::Claude, access, choice.launcher, look)
            .on_press(act(Dm::ChoosePrAgent(ItemAgent::Claude))),
        agent_choice(ItemAgent::Codex, access, choice.launcher, look)
            .on_press(act(Dm::ChoosePrAgent(ItemAgent::Codex))),
        agent_choice(ItemAgent::Antigravity, access, choice.launcher, look)
            .on_press(act(Dm::ChoosePrAgent(ItemAgent::Antigravity))),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    let body = column![
        ui::t(
            look,
            Role::Body,
            "The selected agent will receive this prompt and open a pull request worktree."
        ),
        ui::tile(
            look,
            ui::Tile::Well,
            ui::t(look, Role::MonoSm, choice.prompt.clone())
        )
        .width(Length::Fill),
        choices,
    ]
    .spacing(ui::tokens::SP3);
    let dialog = ui::dialog_frame(
        look,
        choice.title.clone(),
        body.into(),
        vec![ui::btn(look, Kind::Default, "Cancel")
            .on_press(act(Dm::CancelPrAgent))
            .into()],
    );
    Some(ui::modal(
        look,
        Space::new(),
        dialog,
        act(Dm::CancelPrAgent),
    ))
}

/// The dialogs stacked over the Delivery page.
pub(super) fn delivery_dialogs(
    state: &DeliveryState,
    access: FullAccess,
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
    if let Some(dialog) = item_agent_dialog(state, access, &look) {
        layers.push(dialog);
    }
    if let Some(dialog) = pr_agent_dialog(state, access, &look) {
        layers.push(dialog);
    }
    if let Some(dialog) = delivery_review::confirm_dialog(state, p) {
        layers.push(dialog);
    }
    layers
}
