//! The details panel beside the Missions board: the selected task's facts, its acceptance tests, owned files, verification, the
//! stop control, the worker timeline and the model capacity.

use super::widgets::{bold, control, danger, primary, surface};
use crate::app::Msg;
use crate::missions_ui::board;
use crate::missions_ui::gate::MissionAction;
use crate::missions_ui::tasks;
use crate::missions_ui::MissionsState;
use crate::theme::{Palette, RADIUS_CONTROL};
use dawsha_missions::merge::TaskDiff;
use dawsha_missions::view::MissionView;
use dawsha_missions::VerifyStatus;
use iced::widget::{button, column, container, row, scrollable, text, Column, Space};
use iced::{Border, Element, Font, Length, Padding};

/// The details of the selected task, in a panel of its own.
pub(super) fn details(state: &MissionsState, m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let i = state.task;
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let mut panel = Column::new().spacing(10);
    panel = panel.push(
        text(board::task_heading(&task.title).to_string())
            .size(15)
            .font(bold())
            .color(p.text),
    );
    panel = panel.push(
        row![
            text(board::task_word(m, i)).size(12).color(p.text2),
            text(format!("{} · {}", task.id, task.milestone))
                .size(11)
                .color(p.text3),
        ]
        .spacing(10),
    );
    let rest = task
        .title
        .trim()
        .split('\n')
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    if !rest.trim().is_empty() {
        panel = panel.push(text(rest.trim().to_string()).size(12).color(p.text2));
    }
    if let Some(summary) = m.tasks.get(i).and_then(|t| t.summary.clone()) {
        panel = panel.push(text(summary).size(12).color(p.text2));
    }
    panel = panel.push(facts(m, i, p));
    panel = panel.push(section("Acceptance tests, checked by a reviewer", p));
    for test in &task.tests {
        panel = panel.push(text(format!("• {test}")).size(12).color(p.text));
    }
    panel = panel.push(section(
        &format!("Owned files in {}", repo_name(&task.repo)),
        p,
    ));
    for path in &task.paths {
        panel = panel.push(
            text(path.clone())
                .size(12)
                .font(Font::MONOSPACE)
                .color(p.text),
        );
    }
    panel = panel.push(checkpoint_note(m, i, p));
    panel = panel.push(verification(m, i, p));
    panel = panel.push(stop_control(m, i, p));
    panel = panel.push(task_actions(m, i, p));
    panel = panel.push(branch_tools(state, m, i, p));
    panel = panel.push(timeline(m, p));
    panel = panel.push(capacity(m, p));
    container(scrollable(panel).height(Length::Fill))
        .padding(12)
        .width(Length::Fixed(340.0))
        .height(Length::Fill)
        .style(move |_| {
            surface(
                p.surface,
                Some(Border {
                    color: p.line2,
                    width: 1.0,
                    radius: RADIUS_CONTROL.into(),
                }),
            )
        })
        .into()
}

fn section(title: &str, p: Palette) -> Element<'static, Msg> {
    text(title.to_string())
        .size(12)
        .font(bold())
        .color(p.text2)
        .into()
}

fn repo_name(repo: &str) -> String {
    repo.rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or(repo)
        .to_string()
}

fn fact(label: &str, value: String, p: Palette) -> Element<'static, Msg> {
    row![
        container(text(label.to_string()).size(12).color(p.text3)).width(Length::Fixed(96.0)),
        text(value).size(12).color(p.text),
    ]
    .spacing(8)
    .into()
}

fn facts(m: &MissionView, i: usize, p: Palette) -> Element<'static, Msg> {
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let progress = m.tasks.get(i);
    let worker = progress
        .and_then(|t| t.worker.as_deref())
        .map_or("Not assigned yet".to_string(), |id| {
            board::worker_label(m, id)
        });
    let attempts = progress.map_or(0, |t| t.attempts);
    let open = board::open_needs(m, i);
    let waits = if open.is_empty() {
        "Nothing".to_string()
    } else {
        open.join(", ")
    };
    let depends = if task.needs.is_empty() {
        "Nothing".to_string()
    } else {
        task.needs.join(", ")
    };
    column![
        fact("Worker", worker, p),
        fact(
            "Estimate",
            format!(
                "{}, {}% of the quota window",
                board::duration(task.minutes),
                task.quota
            ),
            p
        ),
        fact(
            "Attempts",
            format!("{attempts} of {}", m.plan.retries + 1),
            p
        ),
        fact("Waits for", waits, p),
        fact("Depends on", depends, p),
    ]
    .spacing(4)
    .into()
}

fn checkpoint_note(m: &MissionView, i: usize, p: Palette) -> Element<'static, Msg> {
    let Some(progress) = m.tasks.get(i) else {
        return Space::new().into();
    };
    if progress.branch.is_none() && progress.checkpoint.is_none() {
        return Space::new().into();
    }
    let note = format!(
        "Checkpoint {} on {}",
        progress.checkpoint.clone().unwrap_or_default(),
        progress.branch.clone().unwrap_or_default()
    );
    let mut column = Column::new()
        .spacing(4)
        .push(text(note).size(12).color(p.text2));
    if let Some(merged) = progress.merged_at {
        column = column.push(
            text(format!("Merged into your project on {}", when(merged)))
                .size(12)
                .color(p.text),
        );
    }
    column.into()
}

fn verify_word(status: VerifyStatus) -> &'static str {
    match status {
        VerifyStatus::Pending => "Verifying",
        VerifyStatus::Passed => "Verification passed",
        VerifyStatus::Failed => "Verification failed",
        VerifyStatus::Error => "Verification could not run",
    }
}

fn verification(m: &MissionView, i: usize, p: Palette) -> Element<'static, Msg> {
    let Some(command) = m.plan.tasks.get(i).and_then(|t| t.verify_command.clone()) else {
        return Space::new().into();
    };
    let progress = m.tasks.get(i);
    let mut column = Column::new()
        .spacing(6)
        .push(section("Verification command", p))
        .push(text(command).size(12).font(Font::MONOSPACE).color(p.text));
    column = match progress.and_then(|t| t.verify_status) {
        Some(status) => column.push(text(verify_word(status)).size(12).color(p.text2)),
        None => column.push(
            text("Runs after the worker saves its result.")
                .size(12)
                .color(p.text2),
        ),
    };
    if let Some(output) = progress.and_then(|t| t.verify_output.clone()) {
        column = column.push(
            container(
                scrollable(text(output).size(11).font(Font::MONOSPACE))
                    .height(Length::Fixed(140.0)),
            )
            .width(Length::Fill),
        );
    }
    column.into()
}

fn stop_control(m: &MissionView, i: usize, p: Palette) -> Element<'static, Msg> {
    let active = m.tasks.get(i).is_some_and(|t| t.active && !t.orphaned);
    if !active {
        return Space::new().into();
    }
    button(text("Stop worker").size(13))
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| danger(p, status))
        .on_press(Msg::AskMission(MissionAction::Stop, i))
        .into()
}

/// The commands a task can take besides stopping: recover an interrupted task, or retry a failed one and hand the task to a worker.
fn task_actions(m: &MissionView, i: usize, p: Palette) -> Element<'static, Msg> {
    let Some(t) = m.tasks.get(i) else {
        return Space::new().into();
    };
    let mut actions = Column::new().spacing(6);
    if t.orphaned {
        actions = actions.push(command_button("Recover task", MissionAction::Recover, i, p));
    } else if !t.active && t.state != "done" && m.status != "draft" {
        if t.state == "failed" {
            actions = actions.push(command_button("Retry task", MissionAction::Retry, i, p));
        }
        for (w, member) in m.plan.workers.iter().enumerate() {
            let label = format!("Hand off to {}", board::worker_name(member));
            actions = actions.push(command_button(&label, MissionAction::Handoff(w), i, p));
        }
    }
    actions.into()
}

fn command_button(
    label: &str,
    action: MissionAction,
    i: usize,
    p: Palette,
) -> Element<'static, Msg> {
    button(text(label.to_string()).size(13))
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| control(p, status, false))
        .on_press(Msg::AskMission(action, i))
        .into()
}

/// The branch tools of a task that has a branch: its diff, and the merge into the project once the reviewer accepted it.
fn branch_tools(
    state: &MissionsState,
    m: &MissionView,
    i: usize,
    p: Palette,
) -> Element<'static, Msg> {
    if !tasks::can_inspect(m, i) {
        return Space::new().into();
    }
    let merged_at = m.tasks.get(i).and_then(|t| t.merged_at);
    let mut tools = Column::new()
        .spacing(8)
        .push(section("Changes on this branch", p));
    if let Some(at) = merged_at {
        tools = tools.push(
            text(format!("Merged into your project on {}", when(at)))
                .size(12)
                .color(p.text2),
        );
    }
    let mut row_buttons = row![button(text("Inspect diff").size(13))
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| control(p, status, false))
        .on_press(Msg::InspectMissionDiff(i))]
    .spacing(8);
    if tasks::can_merge(m, i) {
        row_buttons = row_buttons.push(
            button(text("Merge into checkout").size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| primary(p, status))
                .on_press(Msg::MergeMissionTask(i)),
        );
    } else if merged_at.is_none() {
        tools = tools.push(
            text("Merge becomes available after the reviewer accepts this task.")
                .size(12)
                .color(p.text3),
        );
    }
    tools = tools.push(row_buttons);
    if let Some(shown) = state
        .diff
        .as_ref()
        .filter(|d| d.mission_id == m.id && d.index == i)
    {
        tools = tools.push(diff_view(&shown.diff, p));
    }
    tools.into()
}

/// The diff the branch tools read: the stat, then each changed file with its patch.
fn diff_view(diff: &TaskDiff, p: Palette) -> Element<'static, Msg> {
    let stat = if diff.stat.is_empty() {
        "No changes.".to_string()
    } else {
        diff.stat.clone()
    };
    let mut view = Column::new()
        .spacing(6)
        .push(text(stat).size(12).font(Font::MONOSPACE).color(p.text));
    for file in &diff.files {
        view = view.push(
            text(format!("{} ({})", file.path, file.status))
                .size(12)
                .color(p.text2),
        );
        let patch = if file.patch.is_empty() {
            "No text changes.".to_string()
        } else {
            file.patch.clone()
        };
        view = view.push(text(patch).size(11).font(Font::MONOSPACE).color(p.text));
    }
    if diff.truncated {
        view = view.push(
            text(
                "Large diffs are shortened here. Review the full change with git in your project.",
            )
            .size(12)
            .color(p.text3),
        );
    }
    view.into()
}

fn timeline(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let mut column = Column::new().spacing(6).push(section("Worker timeline", p));
    for worker in &m.plan.workers {
        let marker = format!(" {} ", worker.id);
        let starts: Vec<_> = m
            .events
            .iter()
            .filter(|e| e.action.contains(&marker))
            .take(3)
            .collect();
        let mut lane = row![text(board::worker_name(worker)).size(12).color(p.text)].spacing(8);
        if starts.is_empty() {
            lane = lane.push(text("No starts recorded").size(11).color(p.text3));
        }
        for event in starts.into_iter().rev() {
            let last = event.action.rsplit(' ').next().unwrap_or_default();
            lane = lane.push(
                text(format!("{} · {last}", when(event.at)))
                    .size(11)
                    .color(p.text3),
            );
        }
        column = column.push(lane);
    }
    column.into()
}

fn capacity(m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let mut column = Column::new().spacing(6).push(section("Model capacity", p));
    let mut seen: Vec<&str> = Vec::new();
    for worker in &m.plan.workers {
        if seen.contains(&worker.provider.as_str()) {
            continue;
        }
        seen.push(worker.provider.as_str());
        column = column.push(
            row![
                text(worker.provider.clone()).size(12).color(p.text),
                text("No fresh reading").size(11).color(p.text3),
            ]
            .spacing(10),
        );
    }
    let routing = if m.plan.allow_switch == Some(true) {
        "Automatic routing"
    } else {
        "Manual handoffs"
    };
    column
        .push(
            text(format!("{}% reserved · {routing}", m.plan.reserve))
                .size(11)
                .color(p.text3),
        )
        .into()
}

/// A stored time as the local date and minute, or nothing when the time cannot be shown.
pub(super) fn when(at: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
