//! The Missions layout: the mission list, the selected mission's header and milestones, the callout, the tabs and the task list,
//! with the details panel beside them, and the confirmation in front of every command.

use super::dialogs::modal;
use super::missions_details::{details, when};
use super::missions_wizard::wizard_form;
use super::widgets::{bold, control, danger, primary, row_style, segment, surface};
use crate::app::{App, Msg};
use crate::missions_ui::board::{self, MilestoneGroup, NextStep, TaskKey};
use crate::missions_ui::gate::{Ask, MissionAction};
use crate::missions_ui::{MissionTab, MissionsState};
use crate::theme::{Palette, RADIUS_CONTROL};
use dawsha_missions::view::MissionView;
use dawsha_missions::Autonomy;
use iced::widget::{button, column, container, row, scrollable, stack, text, Column, Space};
use iced::{Border, Color, Element, Font, Length, Padding};

/// The whole Missions layout, in place of the pane grid.
pub(super) fn missions_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let content = match &app.missions.wizard {
        Some(wizard) => wizard_form(wizard, &app.missions.goal, &app.settings.recent_folders, p),
        None => board_page(&app.missions, p),
    };
    let mut layers = stack![content];
    if let Some(ask) = &app.missions.ask {
        layers = layers.push(ask_dialog(ask, p));
    }
    layers.into()
}

fn board_page(state: &MissionsState, p: Palette) -> Element<'_, Msg> {
    let mut page = column![picker(state, p)].spacing(10);
    if let Some(notice) = &state.notice {
        page = page.push(text(notice.clone()).size(12).color(p.err));
    }
    if let Some(error) = &state.error {
        page = page.push(error_note(error, p));
    } else if !state.loaded {
        page = page.push(text("Loading missions…").size(12).color(p.text2));
    } else if let Some(m) = state.current() {
        let board = row![board(m, state, p), details(state, m, p)]
            .spacing(12)
            .height(Length::Fill);
        page = page.push(board);
    } else {
        page = page.push(text("No missions yet.").size(12).color(p.text2));
    }
    container(page)
        .padding(Padding::from([8.0, 12.0]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn error_note(error: &str, p: Palette) -> Element<'_, Msg> {
    column![
        text(error.to_string()).size(12).color(p.err),
        button(text("Try again").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::MissionsRead),
    ]
    .spacing(8)
    .into()
}

fn picker(state: &MissionsState, p: Palette) -> Element<'_, Msg> {
    let mut bar = row![button(text("New mission").size(13).font(bold()))
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| primary(p, status))
        .on_press(Msg::NewMission)]
    .spacing(6);
    let current = state.current().map(|m| m.id.as_str());
    for m in &state.missions {
        let selected = current == Some(m.id.as_str());
        bar = bar.push(
            button(text(m.plan.title.clone()).size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, selected))
                .on_press(Msg::SelectMission(m.id.clone())),
        );
    }
    bar.into()
}

fn board(m: &MissionView, state: &MissionsState, p: Palette) -> Element<'static, Msg> {
    let mut column = Column::new()
        .spacing(10)
        .width(Length::FillPortion(3))
        .push(header(m, p));
    if let Some(step) = board::next_step(m) {
        column = column.push(callout(&step, p));
    }
    column = column.push(tabs(state.tab, p));
    column = column.push(tab_content(m, state.tab, state.task, p));
    scrollable(column)
        .spacing(10.0)
        .height(Length::Fill)
        .width(Length::FillPortion(3))
        .into()
}

fn header(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let action = action_button(m, p);
    let edit = edit_button(m, p);
    let title = text(m.plan.title.clone())
        .size(18)
        .font(bold())
        .color(p.text);
    let mut head = row![title, Space::new().width(Length::Fill)].spacing(8);
    if let Some(button) = edit {
        head = head.push(button);
    }
    if let Some(button) = action {
        head = head.push(button);
    }
    column![head, status_line(m, p), milestone_bars(m, p)]
        .spacing(8)
        .into()
}

fn status_line(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let pill = board::status_pill(m);
    let done = m.tasks.iter().filter(|t| t.state == "done").count();
    let active = m.tasks.iter().filter(|t| t.active).count();
    let mode = match m.plan.autonomy {
        Autonomy::Step => "pauses after each dispatch",
        Autonomy::Continuous => "continuous",
    };
    let workers = if m.status == "draft" {
        let n = usize::try_from(m.plan.parallel).unwrap_or(0);
        format!(
            "{n} {} at a time once started",
            plural(n, "worker", "workers")
        )
    } else {
        format!("{active} {} running", plural(active, "worker", "workers"))
    };
    let meta = format!(
        ", {done} of {} tasks done, {workers}, {mode}",
        m.tasks.len()
    );
    row![
        container(text(pill.label).size(11).color(p.text))
            .padding(Padding::from([2.0, 8.0]))
            .style(move |_| surface(p.raised, Some(pill_border(p)))),
        text(meta).size(12).color(p.text2),
    ]
    .spacing(6)
    .into()
}

fn pill_border(p: Palette) -> Border {
    Border {
        color: p.line2,
        width: 1.0,
        radius: RADIUS_CONTROL.into(),
    }
}

/// The header's one command: Start for a draft, Pause while running, Resume when paused, nothing once complete.
/// Opens the plan for editing while no worker runs on it, as the Electron header does.
fn edit_button(m: &MissionView, p: Palette) -> Option<Element<'static, Msg>> {
    if m.status == "running" || m.tasks.iter().any(|t| t.active) {
        return None;
    }
    Some(
        button(text("Edit plan").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::EditMissionPlan)
            .into(),
    )
}

fn action_button(m: &MissionView, p: Palette) -> Option<Element<'static, Msg>> {
    let (label, action) = match m.status.as_str() {
        "draft" => ("Approve and start", MissionAction::Start),
        "running" => ("Pause", MissionAction::Pause),
        "paused" => ("Resume", MissionAction::Resume),
        _ => return None,
    };
    Some(
        button(text(label).size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| primary(p, status))
            .on_press(Msg::AskMission(action, 0))
            .into(),
    )
}

fn milestone_bars(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let mut bars = row![].spacing(8).width(Length::Fill);
    for group in board::milestones(m) {
        bars = bars.push(milestone_bar(&group, p));
    }
    bars.into()
}

fn milestone_bar(group: &MilestoneGroup, p: Palette) -> Element<'static, Msg> {
    let total = group.indexes.len();
    let counted = group.done + group.review + group.work + group.failed;
    let mut track = row![].width(Length::Fill);
    for (count, color) in [
        (group.done, p.accent),
        (group.review, p.needs),
        (group.work, p.working),
        (group.failed, p.err),
        (total.saturating_sub(counted), p.line2),
    ] {
        if let Some(segment) = bar_segment(count, color) {
            track = track.push(segment);
        }
    }
    let label = board::milestone_label(&group.name).to_string();
    let estimate = format!(
        "{total} {}, about {}",
        plural(total, "task", "tasks"),
        board::duration(group.minutes)
    );
    container(
        column![
            track,
            text(label).size(12).color(p.text),
            text(estimate).size(11).color(p.text3),
        ]
        .spacing(4),
    )
    .width(Length::FillPortion(group_portion(total)))
    .into()
}

fn bar_segment(count: usize, color: Color) -> Option<Element<'static, Msg>> {
    (count > 0).then(|| {
        container(Space::new().width(Length::Fill).height(Length::Fixed(6.0)))
            .width(Length::FillPortion(group_portion(count)))
            .style(move |_| surface(color, None))
            .into()
    })
}

fn group_portion(count: usize) -> u16 {
    u16::try_from(count.max(1)).unwrap_or(u16::MAX)
}

fn callout(step: &NextStep, p: Palette) -> Element<'static, Msg> {
    let color = if step.bad { p.err } else { p.text2 };
    let edge = if step.bad { p.err } else { p.line2 };
    container(
        column![
            text(step.title).size(12).font(bold()).color(color),
            text(step.text.clone()).size(13).color(p.text),
        ]
        .spacing(4),
    )
    .padding(10)
    .width(Length::Fill)
    .style(move |_| {
        surface(
            p.surface,
            Some(Border {
                color: edge,
                width: 1.0,
                radius: RADIUS_CONTROL.into(),
            }),
        )
    })
    .into()
}

fn tabs(current: MissionTab, p: Palette) -> Element<'static, Msg> {
    let mut bar = row![].spacing(6);
    for tab in MissionTab::ALL {
        bar = bar.push(segment(
            tab.label(),
            current == tab,
            Msg::SetMissionTab(tab),
            p,
        ));
    }
    bar.into()
}

fn tab_content(
    m: &MissionView,
    tab: MissionTab,
    focused: usize,
    p: Palette,
) -> Element<'static, Msg> {
    match tab {
        MissionTab::Tasks => task_groups(m, false, focused, p),
        MissionTab::Review => task_groups(m, true, focused, p),
        MissionTab::Activity => activity(m, p),
        MissionTab::SharedState => shared_state(m, p),
    }
}

fn task_groups(
    m: &MissionView,
    review_only: bool,
    focused: usize,
    p: Palette,
) -> Element<'static, Msg> {
    if review_only && board::review_indexes(m).is_empty() {
        return text("No tasks waiting for review.")
            .size(12)
            .color(p.text2)
            .into();
    }
    let mut list = Column::new().spacing(6);
    for group in board::milestones(m) {
        let shown: Vec<usize> = group
            .indexes
            .iter()
            .copied()
            .filter(|&i| !review_only || m.tasks.get(i).is_some_and(|t| t.state == "review"))
            .collect();
        if shown.is_empty() {
            continue;
        }
        list = list.push(milestone_heading(&group, p));
        for i in shown {
            list = list.push(task_row(m, i, i == focused, p));
        }
    }
    list.into()
}

fn milestone_heading(group: &MilestoneGroup, p: Palette) -> Element<'static, Msg> {
    let total = group.indexes.len();
    row![
        text(board::milestone_label(&group.name).to_string())
            .size(12)
            .font(bold())
            .color(p.text2),
        text(format!(
            "{total} {}, about {}",
            plural(total, "task", "tasks"),
            board::duration(group.minutes)
        ))
        .size(11)
        .color(p.text3),
    ]
    .spacing(8)
    .into()
}

fn task_row(m: &MissionView, i: usize, focused: bool, p: Palette) -> Element<'static, Msg> {
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let key = board::task_key(m, i).unwrap_or(TaskKey::Queued);
    let mut meta = vec![task.id.clone(), board::prerequisite_text(m, i)];
    if let Some(worker) = m.tasks.get(i).and_then(|t| t.worker.as_deref()) {
        meta.push(board::worker_label(m, worker));
    }
    meta.push(format!(
        "{} · {}% quota",
        board::duration(task.minutes),
        task.quota
    ));
    let heading = board::task_heading(&task.title).to_string();
    let body = column![
        row![
            text(heading).size(13).color(p.text),
            text(board::task_word(m, i))
                .size(11)
                .color(key_color(key, p)),
        ]
        .spacing(10),
        text(meta.join(" · ")).size(11).color(p.text3),
    ]
    .spacing(4);
    button(body)
        .width(Length::Fill)
        .padding(8)
        .style(move |_, status| row_style(p, status, focused))
        .on_press(Msg::SelectMissionTask(i))
        .into()
}

fn key_color(key: TaskKey, p: Palette) -> Color {
    match key {
        TaskKey::Done => p.accent,
        TaskKey::Review | TaskKey::Interrupted => p.needs,
        TaskKey::Work => p.working,
        TaskKey::Failed => p.err,
        TaskKey::Queued => p.text2,
    }
}

fn activity(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(6);
    for event in &m.events {
        list = list.push(
            row![
                text(when(event.at)).size(11).color(p.text3),
                text(event.action.clone()).size(12).color(p.text),
            ]
            .spacing(10),
        );
    }
    list.into()
}

fn shared_state(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let mut list = column![
        text("Constraints").size(12).font(bold()).color(p.text2),
        text(m.plan.constraints.clone()).size(12).color(p.text),
    ]
    .spacing(6);
    if let Some(bases) = &m.plan.bases {
        for (repo, sha) in bases {
            let short: String = sha.chars().take(9).collect();
            list = list.push(
                row![
                    text(repo.clone()).size(12).color(p.text),
                    text(short).size(11).font(Font::MONOSPACE).color(p.text3),
                ]
                .spacing(10),
            );
        }
    }
    for (i, task) in m.tasks.iter().enumerate() {
        if task.checkpoint.is_none() && task.summary.is_none() {
            continue;
        }
        let id = m
            .plan
            .tasks
            .get(i)
            .map_or("", |t| t.id.as_str())
            .to_string();
        let checkpoint = task.checkpoint.clone().unwrap_or_default();
        let summary = task.summary.clone().unwrap_or_default();
        list = list.push(
            column![
                row![
                    text(id).size(12).color(p.text),
                    text(checkpoint)
                        .size(11)
                        .font(Font::MONOSPACE)
                        .color(p.text3),
                ]
                .spacing(10),
                text(summary).size(12).color(p.text2),
            ]
            .spacing(4),
        );
    }
    list.into()
}

fn ask_dialog(ask: &Ask, p: Palette) -> Element<'static, Msg> {
    let mut card = column![
        text(ask.title.clone()).size(16).font(bold()).color(p.text),
        text(ask.body.clone()).size(13).color(p.text2),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    for (id, command) in &ask.commands {
        card = card.push(
            text(format!("{id}: {command}"))
                .size(12)
                .font(Font::MONOSPACE)
                .color(p.text),
        );
    }
    let confirm_style = ask.danger;
    let confirm = button(text(ask.label.clone()).size(13).font(bold()))
        .padding(Padding::from([5.0, 12.0]))
        .on_press(Msg::ConfirmMissionAsk);
    let confirm = if confirm_style {
        confirm.style(move |_, status| danger(p, status))
    } else {
        confirm.style(move |_, status| primary(p, status))
    };
    card = card.push(
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelMissionAsk),
            confirm,
        ]
        .spacing(8),
    );
    modal(card, p)
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 {
        one
    } else {
        many
    }
}
