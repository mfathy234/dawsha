//! The selected mission task's facts, review criteria, branch controls and worker context.

use crate::app::Msg;
use crate::missions_ui::board;
use crate::missions_ui::gate::MissionAction;
use crate::missions_ui::tasks;
use crate::missions_ui::MissionsState;
use crate::theme::Palette;
use crate::ui::{self, Look, Role, Tone};
use dawsha_missions::merge::TaskDiff;
use dawsha_missions::view::MissionView;
use dawsha_missions::VerifyStatus;
use iced::widget::{column, row, scrollable, Space};
use iced::{Element, Length};

/// The details panel beside the Missions board.
pub(super) fn details(state: &MissionsState, m: &MissionView, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let i = state.task;
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let rest = task
        .title
        .trim()
        .split('\n')
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    let mut intro = column![
        row![
            ui::chip::<Msg>(&look, state_tone(m, i), board::task_word(m, i)),
            ui::t(
                &look,
                Role::Secondary,
                format!("{} · {}", task.id, task.milestone)
            ),
        ]
        .spacing(ui::tokens::SP2),
        ui::t(
            &look,
            Role::PageTitle,
            board::task_heading(&task.title).to_string()
        ),
    ]
    .spacing(ui::tokens::SP2);
    if !rest.trim().is_empty() {
        intro = intro.push(ui::t(&look, Role::Secondary, rest.trim().to_string()));
    }
    if let Some(summary) = m.tasks.get(i).and_then(|t| t.summary.clone()) {
        intro = intro.push(ui::t(&look, Role::Secondary, summary));
    }
    let mut panel = column![
        ui::card_headed(&look, "Task", vec![], intro),
        ui::card_headed(&look, "Task facts", vec![], facts(m, i, &look)),
    ]
    .spacing(ui::tokens::SP4);
    if !task.tests.is_empty() {
        let checks = task
            .tests
            .iter()
            .fold(column![].spacing(ui::tokens::SP2), |col, test| {
                col.push(ui::t(&look, Role::Body, format!("• {test}")))
            });
        panel = panel.push(ui::card_headed(
            &look,
            "Acceptance tests, checked by a reviewer",
            vec![],
            checks,
        ));
    }
    if !task.paths.is_empty() {
        let paths = task
            .paths
            .iter()
            .fold(column![].spacing(ui::tokens::SP1), |col, path| {
                col.push(ui::t(&look, Role::MonoSm, path.clone()))
            });
        panel = panel.push(ui::card_headed(
            &look,
            format!("Owned files in {}", repo_name(&task.repo)),
            vec![],
            paths,
        ));
    }
    panel = panel
        .push(checkpoint_note(m, i, &look))
        .push(verification(m, i, &look))
        .push(stop_control(m, i, &look))
        .push(task_actions(m, i, &look))
        .push(branch_tools(state, m, i, &look))
        .push(timeline(m, &look))
        .push(capacity(m, &look));
    scrollable(panel)
        .spacing(ui::tokens::SP3)
        .width(Length::FillPortion(2))
        .height(Length::Fill)
        .into()
}

fn state_tone(m: &MissionView, i: usize) -> Tone {
    match board::task_key(m, i).unwrap_or(board::TaskKey::Queued) {
        board::TaskKey::Done => Tone::Done,
        board::TaskKey::Review | board::TaskKey::Interrupted => Tone::Needs,
        board::TaskKey::Work => Tone::Accent,
        board::TaskKey::Failed => Tone::Error,
        board::TaskKey::Queued => Tone::Muted,
    }
}

fn repo_name(repo: &str) -> String {
    repo.rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or(repo)
        .to_string()
}

fn fact(look: &Look, label: &str, value: String) -> Element<'static, Msg> {
    ui::setting_row(
        look,
        label.to_string(),
        None,
        ui::t(look, Role::Body, value),
    )
}

fn facts(m: &MissionView, i: usize, look: &Look) -> Element<'static, Msg> {
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let progress = m.tasks.get(i);
    let worker = progress.and_then(|t| t.worker.as_deref()).map_or_else(
        || "Not assigned yet".to_string(),
        |id| board::worker_label(m, id),
    );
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
    ui::panel(
        look,
        vec![
            fact(look, "Worker", worker),
            fact(
                look,
                "Estimate",
                format!(
                    "{}, {}% of the quota window",
                    board::duration(task.minutes),
                    task.quota
                ),
            ),
            fact(
                look,
                "Attempts",
                format!(
                    "{} of {}",
                    progress.map_or(0, |t| t.attempts),
                    m.plan.retries + 1
                ),
            ),
            fact(look, "Waits for", waits),
            fact(look, "Depends on", depends),
        ],
    )
}

fn checkpoint_note(m: &MissionView, i: usize, look: &Look) -> Element<'static, Msg> {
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
    let mut content = column![ui::t(look, Role::Secondary, note)].spacing(ui::tokens::SP1);
    if let Some(merged) = progress.merged_at {
        content = content.push(ui::t(
            look,
            Role::Body,
            format!("Merged into your project on {}", when(merged)),
        ));
    }
    ui::card(look, content).into()
}

fn verify_word(status: VerifyStatus) -> &'static str {
    match status {
        VerifyStatus::Pending => "Verifying",
        VerifyStatus::Passed => "Verification passed",
        VerifyStatus::Failed => "Verification failed",
        VerifyStatus::Error => "Verification could not run",
    }
}

fn verification(m: &MissionView, i: usize, look: &Look) -> Element<'static, Msg> {
    let Some(command) = m.plan.tasks.get(i).and_then(|t| t.verify_command.clone()) else {
        return Space::new().into();
    };
    let progress = m.tasks.get(i);
    let mut content = column![
        ui::tile(look, ui::Tile::Well, ui::t(look, Role::MonoSm, command)),
        ui::t(
            look,
            Role::Secondary,
            progress.and_then(|t| t.verify_status).map_or_else(
                || "Runs after the worker saves its result.".to_string(),
                |status| verify_word(status).to_string(),
            )
        ),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(output) = progress.and_then(|t| t.verify_output.clone()) {
        content = content.push(ui::tile(
            look,
            ui::Tile::Well,
            scrollable(ui::t(look, Role::MonoSm, output)).height(Length::Fixed(140.0)),
        ));
    }
    ui::card_headed(look, "Verification command", vec![], content).into()
}

fn stop_control(m: &MissionView, i: usize, look: &Look) -> Element<'static, Msg> {
    let active = m.tasks.get(i).is_some_and(|t| t.active && !t.orphaned);
    if !active {
        return Space::new().into();
    }
    ui::btn(look, ui::Kind::Danger, "Stop worker")
        .on_press(Msg::AskMission(MissionAction::Stop, i))
        .into()
}

fn task_actions(m: &MissionView, i: usize, look: &Look) -> Element<'static, Msg> {
    let Some(t) = m.tasks.get(i) else {
        return Space::new().into();
    };
    let mut actions = row![].spacing(ui::tokens::SP2);
    if t.orphaned {
        actions = actions.push(command_button(
            "Recover task",
            MissionAction::Recover,
            i,
            look,
        ));
    } else if !t.active && t.state != "done" && m.status != "draft" {
        if t.state == "failed" {
            actions = actions.push(command_button("Retry task", MissionAction::Retry, i, look));
        }
        for (w, member) in m.plan.workers.iter().enumerate() {
            actions = actions.push(command_button(
                &format!("Hand off to {}", board::worker_name(member)),
                MissionAction::Handoff(w),
                i,
                look,
            ));
        }
    }
    actions.into()
}

fn command_button(
    label: &str,
    action: MissionAction,
    i: usize,
    look: &Look,
) -> Element<'static, Msg> {
    ui::btn(look, ui::Kind::Default, label.to_string())
        .on_press(Msg::AskMission(action, i))
        .into()
}

fn branch_tools(
    state: &MissionsState,
    m: &MissionView,
    i: usize,
    look: &Look,
) -> Element<'static, Msg> {
    if !tasks::can_inspect(m, i) {
        return Space::new().into();
    }
    let merged_at = m.tasks.get(i).and_then(|t| t.merged_at);
    let mut content = column![].spacing(ui::tokens::SP2);
    if let Some(at) = merged_at {
        content = content.push(ui::t(
            look,
            Role::Secondary,
            format!("Merged into your project on {}", when(at)),
        ));
    } else if !tasks::can_merge(m, i) {
        content = content.push(ui::t(
            look,
            Role::Secondary,
            "Merge becomes available after the reviewer accepts this task.",
        ));
    }
    let mut actions =
        row![ui::btn(look, ui::Kind::Default, "Inspect diff").on_press(Msg::InspectMissionDiff(i))]
            .spacing(ui::tokens::SP2);
    if tasks::can_merge(m, i) {
        actions = actions.push(
            ui::btn(look, ui::Kind::Primary, "Merge into checkout")
                .on_press(Msg::MergeMissionTask(i)),
        );
    }
    content = content.push(actions);
    if let Some(shown) = state
        .diff
        .as_ref()
        .filter(|d| d.mission_id == m.id && d.index == i)
    {
        content = content.push(diff_view(&shown.diff, look));
    }
    ui::card_headed(look, "Changes on this branch", vec![], content).into()
}

fn diff_view(diff: &TaskDiff, look: &Look) -> Element<'static, Msg> {
    let stat = if diff.stat.is_empty() {
        "No changes.".to_string()
    } else {
        diff.stat.clone()
    };
    let mut content = column![ui::t(look, Role::MonoSm, stat)].spacing(ui::tokens::SP2);
    for file in &diff.files {
        let patch = if file.patch.is_empty() {
            "No text changes.".to_string()
        } else {
            file.patch.clone()
        };
        content = content.push(ui::tile(
            look,
            ui::Tile::Well,
            column![
                ui::t(
                    look,
                    Role::CardTitle,
                    format!("{} ({})", file.path, file.status)
                ),
                ui::t(look, Role::MonoSm, patch),
            ]
            .spacing(ui::tokens::SP1),
        ));
    }
    if diff.truncated {
        content = content.push(ui::t(
            look,
            Role::Secondary,
            "Large diffs are shortened here. Review the full change with git in your project.",
        ));
    }
    content.into()
}

fn timeline(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let mut content = column![].spacing(ui::tokens::SP2);
    for worker in &m.plan.workers {
        let marker = format!(" {} ", worker.id);
        let starts: Vec<_> = m
            .events
            .iter()
            .filter(|e| e.action.contains(&marker))
            .take(3)
            .collect();
        let mut lane =
            row![ui::t(look, Role::Label, board::worker_name(worker))].spacing(ui::tokens::SP2);
        if starts.is_empty() {
            lane = lane.push(ui::t(look, Role::Caption, "No starts recorded"));
        }
        for event in starts.into_iter().rev() {
            let last = event.action.rsplit(' ').next().unwrap_or_default();
            lane = lane.push(ui::t(
                look,
                Role::Caption,
                format!("{} · {last}", when(event.at)),
            ));
        }
        content = content.push(lane);
    }
    ui::card_headed(look, "Worker timeline", vec![], content).into()
}

fn capacity(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let mut content = column![].spacing(ui::tokens::SP2);
    let mut seen: Vec<&str> = Vec::new();
    for worker in &m.plan.workers {
        if seen.contains(&worker.provider.as_str()) {
            continue;
        }
        seen.push(worker.provider.as_str());
        content = content.push(
            row![
                ui::t(look, Role::Label, worker.provider.clone()),
                Space::new().width(Length::Fill),
                ui::t(look, Role::Secondary, "No fresh reading"),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    let routing = if m.plan.allow_switch == Some(true) {
        "Automatic routing"
    } else {
        "Manual handoffs"
    };
    content = content.push(ui::t(
        look,
        Role::Caption,
        format!("{}% reserved · {routing}", m.plan.reserve),
    ));
    ui::card_headed(look, "Model capacity", vec![], content).into()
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
