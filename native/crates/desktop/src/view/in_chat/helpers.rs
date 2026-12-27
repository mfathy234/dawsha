//! The Helpers card: the session's own sub-agents and the other agent's workers it started, running ones first.

use super::{card, empty, now_ms};
use crate::app::Msg;
use crate::panel::{ChatCard, SessionState};
use crate::ui::{self, icons, Ink, Lead, Look, Role, Tone};
use dawsha_agents::worker_logs::WorkerState;
use dawsha_agents::workers::AgentKind;
use iced::widget::{column, container, Column};
use iced::Element;

pub(super) struct Helper {
    id: String,
    state: WorkerState,
    name: String,
    kind: String,
    model: String,
    tokens: u64,
    started_at_ms: i64,
    ended_at_ms: i64,
    task: String,
    recent: Vec<String>,
    result: String,
}

pub(super) struct Helpers {
    rows: Vec<Helper>,
    pub(super) running: usize,
}

pub(super) fn helpers(state: &SessionState) -> Helpers {
    let mut rows = state
        .workers
        .iter()
        .map(|worker| {
            let running = worker.state == WorkerState::Running;
            let name = if running && !worker.activity.is_empty() {
                format!("{} · {}", worker.title, worker.activity)
            } else {
                worker.title.clone()
            };
            Helper {
                id: worker.id.clone(),
                state: worker.state,
                name,
                kind: match worker.agent {
                    AgentKind::Claude => "Claude",
                    AgentKind::Codex => "Codex",
                }
                .to_string(),
                model: worker.model.clone(),
                tokens: worker.tokens,
                started_at_ms: worker.started_at_ms,
                ended_at_ms: worker.ended_at_ms,
                task: worker.title.clone(),
                recent: worker.recent.clone(),
                result: worker.result.clone(),
            }
        })
        .collect::<Vec<_>>();
    for helper in &state.inventory.helpers {
        if state.workers.iter().any(|worker| worker.id == helper.id) {
            continue;
        }
        let status = match helper.status.as_str() {
            "running" => WorkerState::Running,
            "failed" => WorkerState::Failed,
            "stopped" => WorkerState::Stopped,
            _ => WorkerState::Done,
        };
        let running = status == WorkerState::Running;
        let name = if (running && !helper.activity.is_empty()) || helper.label.is_empty() {
            helper.activity.clone()
        } else {
            helper.label.clone()
        };
        rows.push(Helper {
            id: helper.id.clone(),
            state: status,
            name,
            kind: helper.kind.clone(),
            model: helper.model.clone(),
            tokens: helper.tokens,
            started_at_ms: helper.started_at_ms,
            ended_at_ms: helper.ended_at_ms,
            task: helper.label.clone(),
            recent: helper.recent.clone(),
            result: helper.result.clone(),
        });
    }
    rows.sort_by_key(|row| {
        (
            row.state != WorkerState::Running,
            std::cmp::Reverse(row.started_at_ms),
        )
    });
    let running = rows
        .iter()
        .filter(|row| row.state == WorkerState::Running)
        .count();
    Helpers { rows, running }
}

pub(super) fn helpers_card(
    look: &Look,
    state: &SessionState,
    helpers: Helpers,
) -> Element<'static, Msg> {
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if helpers.rows.is_empty() {
        content = content.push(empty(
            look,
            "No helpers started yet. A helper is a sub-agent the session starts for part of the job.",
        ));
    }
    let count = if helpers.running > 0 {
        format!("{} running", helpers.running)
    } else if helpers.rows.is_empty() {
        String::new()
    } else {
        helpers.rows.len().to_string()
    };
    let warn = helpers
        .rows
        .iter()
        .any(|row| row.state == WorkerState::Failed);
    for helper in helpers.rows {
        let open = state.open_worker.as_deref() == Some(helper.id.as_str());
        content = content.push(helper_row(look, helper, open));
    }
    card(look, state, ChatCard::Helpers, count, warn, content)
}

fn helper_row(look: &Look, helper: Helper, open: bool) -> Column<'static, Msg> {
    let mark = match helper.state {
        WorkerState::Running => ui::spinner::spinner(look),
        WorkerState::Done => ui::icon_ink(look, icons::CHECK, ui::tokens::ICON_MD, Ink::Done),
        WorkerState::Failed => {
            ui::icon_ink(look, icons::CIRCLE_ALERT, ui::tokens::ICON_MD, Ink::Danger)
        }
        WorkerState::Stopped => ui::icon_ink(look, icons::CLOSE, ui::tokens::ICON_MD, Ink::Text3),
    };
    let mut meta = vec![helper.kind.clone()];
    if !helper.model.is_empty() {
        meta.push(helper.model.clone());
    }
    let running = helper.state == WorkerState::Running;
    let end = if helper.ended_at_ms > 0 {
        helper.ended_at_ms
    } else if running {
        now_ms()
    } else {
        0
    };
    if helper.started_at_ms > 0 && end >= helper.started_at_ms {
        meta.push(elapsed((end - helper.started_at_ms) / 1000));
    }
    if running && helper.tokens > 0 {
        meta.push(format!("↓ {}", short(helper.tokens)));
    }
    meta.retain(|part| !part.is_empty());
    let mut row = ui::list_row(look, helper.name)
        .lead(Lead::Element(mark))
        .secondary(meta.join(" · "))
        .on_press(Msg::ToggleWorker(helper.id));
    row = match helper.state {
        WorkerState::Failed => {
            row.trailing(ui::chip(look, Tone::Error, "Failed").size(ui::ChipSize::Sm))
        }
        WorkerState::Stopped => {
            row.trailing(ui::chip(look, Tone::Muted, "Stopped").size(ui::ChipSize::Sm))
        }
        WorkerState::Running | WorkerState::Done => row.trailing(ui::icon_ink(
            look,
            if open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            },
            ui::tokens::ICON_SM,
            Ink::Text3,
        )),
    };
    let mut content = column![row].spacing(ui::tokens::SP1);
    if !open {
        return content;
    }
    let detail = |label: &'static str, text: String, ink: Ink| {
        container(
            column![
                ui::tc(look, Role::Caption, Ink::Text3, label),
                ui::tc(look, Role::Secondary, ink, text)
            ]
            .spacing(ui::tokens::SP_H),
        )
        .padding([0.0, ui::tokens::SP3])
    };
    if !helper.task.is_empty() {
        content = content.push(detail("Task", helper.task, Ink::Text));
    }
    if !helper.model.is_empty() {
        content = content.push(detail("Model", helper.model, Ink::Text));
    }
    if !helper.recent.is_empty() {
        let steps = helper
            .recent
            .iter()
            .rev()
            .take(6)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        content = content.push(detail("Latest steps", steps, Ink::Text2));
    }
    if !helper.result.is_empty() {
        content = content.push(detail("Result", helper.result, Ink::Text2));
    }
    content
}

fn elapsed(seconds: i64) -> String {
    let minutes = seconds / 60;
    let hours = minutes / 60;
    if hours > 0 {
        format!("{hours}h {}m", minutes % 60)
    } else if minutes > 0 {
        format!("{minutes}m {}s", seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

/// 3200 reads as `3.2k`.
fn short(count: u64) -> String {
    if count < 1000 {
        count.to_string()
    } else if count < 1_000_000 {
        format!("{}.{}k", count / 1000, count % 1000 / 100)
    } else {
        format!("{}.{}M", count / 1_000_000, count % 1_000_000 / 100_000)
    }
}
