//! The panel of the chosen task: its facts, review criteria, files, verification, branch changes, controls, the workers' starts
//! and the capacity left to each model.

use super::missions::task_state;
use super::missions_lanes::{capacity, timeline};
use crate::app::Msg;
use crate::missions_ui::board;
use crate::missions_ui::gate::MissionAction;
use crate::missions_ui::tasks;
use crate::missions_ui::MissionsState;
use crate::settings::Theme;
use crate::ui::{self, mission as parts, Ink, Look, Role};
use dawsha_missions::merge::TaskDiff;
use dawsha_missions::view::MissionView;
use dawsha_missions::VerifyStatus;
use iced::alignment::Vertical;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

pub(super) type Parts<'a> = Vec<Element<'a, Msg>>;

/// What the panel holds, from the top.
pub(super) fn details<'a>(
    state: &MissionsState,
    m: &MissionView,
    theme: Theme,
    look: &Look,
    compact: bool,
) -> Parts<'a> {
    let i = state.task;
    let (Some(task), Some(progress)) = (m.plan.tasks.get(i), m.tasks.get(i)) else {
        return Vec::new();
    };
    let rest = task
        .title
        .trim()
        .split('\n')
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    let mut out: Parts<'a> = vec![
        parts::title(look, board::task_heading(&task.title), compact),
        row![
            parts::state(look, board::task_word(m, i), task_state(m, i), false),
            Space::new().width(Length::Fill),
            ui::t(
                look,
                Role::Secondary,
                format!("{}, {}", task.id, task.milestone)
            ),
        ]
        .align_y(Vertical::Center)
        .into(),
    ];
    if !rest.trim().is_empty() {
        out.push(ui::wizard::hint(look, rest.trim().to_string()));
    }
    if let Some(summary) = &progress.summary {
        out.push(ui::wizard::hint(look, summary.clone()));
    }
    out.push(facts(m, i, look));
    out.push(parts::part(look, "Acceptance tests, checked by a reviewer"));
    out.push(
        column(
            task.tests
                .iter()
                .map(|test| ui::t(look, Role::Body, format!("\u{200E}  •  {test}")).into()),
        )
        .spacing(4)
        .into(),
    );
    out.push(parts::part(
        look,
        format!("Owned files in {}", repo_name(&task.repo)),
    ));
    out.push(parts::wrapped(
        task.paths
            .iter()
            .map(|path| parts::tag(look, path.clone(), None))
            .collect(),
    ));
    if progress.branch.is_some() || progress.checkpoint.is_some() {
        out.push(ui::wizard::hint(
            look,
            format!(
                "Checkpoint {} on {}",
                progress.checkpoint.as_deref().unwrap_or_default(),
                progress.branch.as_deref().unwrap_or_default()
            ),
        ));
    }
    verification(state, m, i, look, &mut out);
    branch_tools(state, m, i, look, &mut out);
    actions(state, m, i, look, &mut out);
    timeline(m, theme, look, &mut out);
    capacity(state, m, theme, look, &mut out);
    out
}

fn repo_name(repo: &str) -> String {
    repo.rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or(repo)
        .to_string()
}

fn facts<'a>(m: &MissionView, i: usize, look: &Look) -> Element<'a, Msg> {
    let (Some(task), Some(progress)) = (m.plan.tasks.get(i), m.tasks.get(i)) else {
        return Space::new().into();
    };
    let value = |words: String| -> Element<'a, Msg> { ui::t(look, Role::Body, words).into() };
    let worker = progress.worker.as_deref().map_or_else(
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
        value("Nothing".into())
    } else {
        parts::wrapped(
            task.needs
                .iter()
                .map(|id| {
                    let at = m.plan.tasks.iter().position(|t| &t.id == id);
                    parts::tag(look, id.clone(), at.map(Msg::SelectMissionTask))
                })
                .collect(),
        )
    };
    column![
        parts::fact(look, "Worker", value(worker)),
        parts::fact(
            look,
            "Estimate",
            value(format!(
                "{}, {}% of the quota window",
                board::duration(task.minutes),
                task.quota
            ))
        ),
        parts::fact(
            look,
            "Attempts",
            value(format!("{} of {}", progress.attempts, m.plan.retries + 1))
        ),
        parts::fact(look, "Waits for", value(waits)),
        parts::fact(look, "Depends on", depends),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn verify_word(status: VerifyStatus) -> &'static str {
    match status {
        VerifyStatus::Pending => "Verifying",
        VerifyStatus::Passed => "Verification passed",
        VerifyStatus::Failed => "Verification failed",
        VerifyStatus::Error => "Verification could not run",
    }
}

fn log<'a>(
    state: &MissionsState,
    look: &Look,
    key: String,
    title: String,
    content: &str,
    out: &mut Parts<'a>,
) {
    let open = state.open_logs.contains(&key);
    out.push(parts::summary(look, title, open, Msg::MissionLog(key)));
    if open {
        out.push(parts::output(look, content));
    }
}

fn verification<'a>(
    state: &MissionsState,
    m: &MissionView,
    i: usize,
    look: &Look,
    out: &mut Parts<'a>,
) {
    let (Some(command), Some(progress)) = (
        m.plan.tasks.get(i).and_then(|t| t.verify_command.as_ref()),
        m.tasks.get(i),
    ) else {
        return;
    };
    out.push(parts::part(look, "Verification command"));
    out.push(ui::t(look, Role::MonoSm, command.clone()).into());
    match progress.verify_status {
        Some(status) => {
            let ink = match status {
                VerifyStatus::Failed | VerifyStatus::Error => Ink::Danger,
                VerifyStatus::Passed => Ink::Text,
                VerifyStatus::Pending => Ink::Text2,
            };
            out.push(ui::tc(look, Role::Body, ink, verify_word(status)).into());
        }
        None => out.push(ui::wizard::hint(
            look,
            "Runs after the worker saves its result.",
        )),
    }
    if let Some(output) = &progress.verify_output {
        log(
            state,
            look,
            format!("{}/{i}/output", m.id),
            "Output".into(),
            output,
            out,
        );
    }
}

fn branch_tools<'a>(
    state: &MissionsState,
    m: &MissionView,
    i: usize,
    look: &Look,
    out: &mut Parts<'a>,
) {
    if !tasks::can_inspect(m, i) {
        return;
    }
    out.push(parts::part(look, "Changes on this branch"));
    let merged_at = m.tasks.get(i).and_then(|t| t.merged_at);
    let mergeable = tasks::can_merge(m, i);
    if let Some(at) = merged_at {
        out.push(ui::wizard::hint(
            look,
            format!("Merged into your project on {}", when(at)),
        ));
    }
    let mut buttons = vec![parts::round(
        look,
        parts::Press::Quiet,
        "Inspect diff",
        Msg::InspectMissionDiff(i),
        false,
    )];
    if mergeable {
        buttons.push(
            ui::btn(look, ui::Kind::Primary, "Merge into checkout")
                .on_press(Msg::MergeMissionTask(i))
                .into(),
        );
    }
    out.push(parts::wrapped(buttons));
    if merged_at.is_none() && !mergeable {
        out.push(ui::wizard::hint(
            look,
            "Merge becomes available after the reviewer accepts this task.",
        ));
    }
    if let Some(shown) = state
        .diff
        .as_ref()
        .filter(|d| d.mission_id == m.id && d.index == i)
    {
        diff_view(state, &shown.diff, &m.id, look, out);
    }
}

fn diff_view<'a>(
    state: &MissionsState,
    diff: &TaskDiff,
    mission: &str,
    look: &Look,
    out: &mut Parts<'a>,
) {
    let stat = if diff.stat.is_empty() {
        "No changes."
    } else {
        &diff.stat
    };
    out.push(parts::output(look, stat));
    for file in &diff.files {
        let patch = if file.patch.is_empty() {
            "No text changes."
        } else {
            &file.patch
        };
        log(
            state,
            look,
            format!("{mission}/{}", file.path),
            format!("{} ({})", file.path, file.status),
            patch,
            out,
        );
    }
    if diff.truncated {
        out.push(ui::wizard::hint(
            look,
            "Large diffs are shortened here. Review the full change with git in your project.",
        ));
    }
}

fn actions<'a>(state: &MissionsState, m: &MissionView, i: usize, look: &Look, out: &mut Parts<'a>) {
    let Some(t) = m.tasks.get(i) else {
        return;
    };
    let ask = |label: &'static str, action: MissionAction| {
        parts::round(
            look,
            parts::Press::Quiet,
            label,
            Msg::AskMission(action, i),
            true,
        )
    };
    if t.orphaned {
        out.push(ask("Recover task", MissionAction::Recover));
    } else if t.active {
        out.push(ask("Stop worker", MissionAction::Stop));
    } else if t.state != "done" && !matches!(m.status.as_str(), "draft" | "aborted") {
        if t.state == "failed" {
            out.push(ask("Retry task", MissionAction::Retry));
        }
        let chosen = state
            .next_worker
            .min(m.plan.workers.len().saturating_sub(1));
        let choices = m
            .plan
            .workers
            .iter()
            .enumerate()
            .map(|(n, w)| ui::Choice::new(n.to_string(), board::worker_name(w)))
            .collect();
        out.push(parts::part(look, "Next worker"));
        out.push(ui::wizard::dropdown(
            look,
            choices,
            &chosen.to_string(),
            |v| Msg::MissionNextWorker(v.parse().unwrap_or(0)),
        ));
        out.push(ask("Hand off task", MissionAction::Handoff(chosen)));
    }
}

fn local(at: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp_millis(at)
        .map(|t| t.with_timezone(&chrono::Local).format(format).to_string())
        .unwrap_or_default()
}

pub(super) fn clock(at: i64) -> String {
    local(at, "%I:%M %p")
}

/// A stored time as the local date and minute, or nothing when the time cannot be shown.
pub(super) fn when(at: i64) -> String {
    local(at, "%Y-%m-%d %H:%M")
}
