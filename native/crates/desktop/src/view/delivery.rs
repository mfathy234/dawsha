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
        ui::btn(look, Kind::Default, "Pull request").on_press(act(Dm::OpenPrTool)),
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
    if state.pr_tool.open {
        return pr_tool_page(state, &look);
    }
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

fn pr_tool_page<'a>(state: &'a DeliveryState, look: &Look) -> Element<'a, Msg> {
    let tool = &state.pr_tool;
    let mut body = column![row![
        ui::t(look, Role::PageTitle, "Pull request"),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Default, "Check again")
            .on_press_maybe((!tool.busy).then_some(act(Dm::OpenPrTool))),
        ui::btn(look, Kind::Default, "Back to Delivery").on_press(act(Dm::ClosePrTool)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap(),]
    .spacing(ui::tokens::SP3);
    if let Some(message) = &tool.notice {
        body = body.push(ui::callout(look, ui::Severity::Info, message.clone(), None));
    }
    match tool.overview.as_ref() {
        None if tool.busy => body = body.push(ui::loading(look, "Reading the pull request…")),
        None => {
            body = body.push(ui::empty_line(
                look,
                "Check the current branch for a pull request.",
            ))
        }
        Some(dawsha_devops::flow::Overview::Unavailable { message, .. })
        | Some(dawsha_devops::flow::Overview::Failed { message }) => {
            body = body.push(ui::callout(
                look,
                ui::Severity::Warning,
                message.clone(),
                None,
            ));
        }
        Some(dawsha_devops::flow::Overview::Ready {
            branch,
            remote,
            pr: None,
            ..
        }) => {
            body = body.push(ui::t(
                look,
                Role::Secondary,
                format!("No pull request for {branch} yet (remote {remote})."),
            ));
            body = body
                .push(
                    ui::field(look, "Title", tool.title.clone())
                        .on_input(|text| act(Dm::PrTitle(text))),
                )
                .push(ui::tc(
                    look,
                    Role::Label,
                    crate::ui::Ink::Text2,
                    "Description",
                ))
                .push(ui::code_editor(
                    look,
                    &tool.body_editor,
                    |action| act(Dm::PrBodyEdit(action)),
                    180.0,
                ))
                .push(
                    ui::field(look, "Base branch (optional)", tool.base.clone())
                        .on_input(|text| act(Dm::PrBase(text))),
                );
            body = body.push(ui::check(look, "Draft", tool.draft, |on| {
                act(Dm::PrDraft(on))
            }));
            body = body.push(
                ui::btn(look, Kind::Primary, "Open pull request")
                    .on_press_maybe((!tool.busy).then_some(act(Dm::CreatePr))),
            );
        }
        Some(dawsha_devops::flow::Overview::Ready {
            branch,
            remote,
            pr: Some(pr),
            checks,
            comments,
        }) => {
            body = body
                .push(ui::t(
                    look,
                    Role::PageTitle,
                    format!("#{} {}", pr.number, pr.title),
                ))
                .push(ui::t(
                    look,
                    Role::Secondary,
                    format!("{} into {} · {} · {}", pr.head, pr.base, branch, remote),
                ))
                .push(ui::t(look, Role::MonoSm, pr.url.clone()));
            if !pr.review_decision.is_empty() {
                body = body.push(ui::t(
                    look,
                    Role::Secondary,
                    format!(
                        "Review: {}",
                        pr.review_decision.replace('_', " ").to_lowercase()
                    ),
                ));
            }
            let mut check_rows =
                column![ui::t(look, Role::Label, "Checks")].spacing(ui::tokens::SP1);
            if checks.is_empty() {
                check_rows = check_rows.push(ui::empty_line(look, "No checks reported."));
            }
            for check in checks {
                check_rows = check_rows.push(ui::t(
                    look,
                    Role::Body,
                    dawsha_devops::prflow::check_line(check),
                ));
            }
            body = body.push(ui::card(look, check_rows));
            let mut comment_rows =
                column![ui::t(look, Role::Label, "Review comments")].spacing(ui::tokens::SP1);
            if comments.is_empty() {
                comment_rows = comment_rows.push(ui::empty_line(look, "No review comments."));
            }
            for comment in comments {
                comment_rows = comment_rows.push(ui::t(
                    look,
                    Role::Body,
                    dawsha_devops::prflow::comment_line(comment),
                ));
            }
            body = body.push(ui::card(look, comment_rows));
        }
    }
    ui::page(look, body)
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
    for (index, thread) in view.threads.iter().enumerate() {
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
        if let Some((id, resolved)) = view.thread_ids.get(index) {
            let actions = row![
                ui::btn(look, Kind::Default, "Reply")
                    .on_press(act(Dm::ReviewReplyThread(id.clone()))),
                ui::btn(
                    look,
                    Kind::Default,
                    if *resolved { "Resolved" } else { "Resolve" }
                )
                .on_press_maybe((!*resolved).then(|| act(Dm::ReviewResolve(id.clone())))),
            ]
            .spacing(ui::tokens::SP2)
            .wrap();
            list = list.push(actions);
        }
    }
    list.into()
}

fn review_controls(pane: &DetailPane, view: &DetailView, look: &Look) -> Element<'static, Msg> {
    let model = crate::delivery_detail::review_view_model(pane);
    let mut controls = column![
        row![
            ui::t(look, Role::Label, "Review"),
            ui::t(look, Role::Secondary, model.reply_target.clone()).width(Length::Fill),
            ui::btn(look, Kind::Default, "Refresh threads").on_press_maybe(
                model
                    .can_refresh_threads
                    .then_some(act(Dm::ReviewRefreshThreads))
            ),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::field(look, "Overall comment or reply", pane.reply_text.clone())
            .on_input(|text| act(Dm::ReviewReplyText(text))),
        row![
            ui::field(look, "File path for line comment", pane.line_path.clone())
                .on_input(|text| act(Dm::ReviewLinePath(text))),
            ui::field(look, "Line", pane.line_number.clone())
                .on_input(|text| act(Dm::ReviewLineNumber(text)))
                .width(Length::Fixed(110.0)),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        changed_file_choices(&model.changed_files, &pane.line_path, look),
        row![
            ui::btn(
                look,
                if pane.line_side == dawsha_devops::model::Side::Left {
                    Kind::Primary
                } else {
                    Kind::Default
                },
                "Left side"
            )
            .on_press(act(Dm::ReviewLineSide(dawsha_devops::model::Side::Left))),
            ui::btn(
                look,
                if pane.line_side == dawsha_devops::model::Side::Right {
                    Kind::Primary
                } else {
                    Kind::Default
                },
                "Right side"
            )
            .on_press(act(Dm::ReviewLineSide(dawsha_devops::model::Side::Right))),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::field(look, "Line comment", pane.line_text.clone())
            .on_input(|text| act(Dm::ReviewLineText(text))),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(message) = &pane.action_notice {
        controls = controls.push(ui::callout(
            look,
            if message.contains("Could not") || message.contains("unavailable") {
                ui::Severity::Error
            } else {
                ui::Severity::Info
            },
            message.clone(),
            None,
        ));
    }
    let mut actions = row![
        ui::btn(look, Kind::Default, "Comment").on_press_maybe((!pane.action_busy).then_some(act(
            Dm::ReviewVote(dawsha_devops::model::ReviewVote::Comment)
        ))),
        ui::btn(look, Kind::Default, "Request changes").on_press_maybe(
            (!pane.action_busy).then_some(act(Dm::ReviewVote(
                dawsha_devops::model::ReviewVote::RequestChanges
            )))
        ),
        ui::btn(look, Kind::Primary, "Approve").on_press_maybe((!pane.action_busy).then_some(act(
            Dm::ReviewVote(dawsha_devops::model::ReviewVote::Approve)
        ))),
    ]
    .spacing(ui::tokens::SP2);
    if !pane.reply_thread.is_empty() {
        actions = actions.push(
            ui::btn(look, Kind::Default, "Add reply")
                .on_press_maybe(model.can_reply.then_some(act(Dm::ReviewReply))),
        );
    }
    controls = controls.push(actions.wrap());
    let _ = view;
    ui::card(look, controls).into()
}

fn changed_file_choices(files: &[String], selected: &str, look: &Look) -> Element<'static, Msg> {
    if files.is_empty() {
        return ui::empty_line(look, "No changed files are available for line comments.");
    }
    let mut choices = row![].spacing(ui::tokens::SP1);
    for path in files {
        choices = choices.push(
            ui::btn(
                look,
                if path == selected {
                    Kind::Primary
                } else {
                    Kind::Default
                },
                path.clone(),
            )
            .on_press(act(Dm::ReviewLinePath(path.clone()))),
        );
    }
    choices.wrap().into()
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
        (Some(view), _) => column![
            row![
                ui::t(
                    look,
                    Role::PageTitle,
                    format!("#{} {}", view.number, view.title)
                )
                .width(Length::Fill),
                ui::btn(look, Kind::Primary, "Start a session on this PR")
                    .on_press(act(Dm::StartPullRequest)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
            detail_body(view, look),
            review_controls(pane, view, look),
            rerun_controls(pane, view, look),
        ]
        .spacing(ui::tokens::SP3)
        .into(),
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

fn rerun_controls(pane: &DetailPane, view: &DetailView, look: &Look) -> Element<'static, Msg> {
    let mut buttons = row![].spacing(ui::tokens::SP2);
    for (id, _name, rerunnable) in &view.pipelines {
        if *rerunnable {
            buttons = buttons.push(
                ui::btn(look, Kind::Default, "Run it again")
                    .on_press_maybe((!pane.action_busy).then(|| act(Dm::ReviewRerun(id.clone())))),
            );
        }
    }
    if view.pipelines.iter().any(|(_, _, rerunnable)| *rerunnable) {
        detail_section("Pipelines", buttons.wrap().into(), look)
    } else {
        ui::empty_line(look, "No pipeline can be rerun.")
    }
}
