//! The foot of the task's panel: when each worker started and the capacity left to each model.

use super::home_marks::agent_mark;
use super::missions_details::{clock, Parts};
use crate::missions_ui::board;
use crate::missions_ui::quota::snapshot;
use crate::missions_ui::MissionsState;
use crate::pane::Kind;
use crate::settings::Theme;
use crate::ui::{self, mission as parts, Look, Role};
use dawsha_missions::quota::{provider_limits, LimitState};
use dawsha_missions::view::MissionView;
use iced::alignment::Vertical;
use iced::widget::{row, Space};
use iced::Length;

fn kind(provider: &str) -> Kind {
    match provider {
        "claude" => Kind::Claude,
        "codex" => Kind::Codex,
        _ => Kind::Antigravity,
    }
}

pub(super) fn timeline<'a>(m: &MissionView, theme: Theme, look: &Look, out: &mut Parts<'a>) {
    out.push(parts::part(look, "Worker timeline"));
    for worker in &m.plan.workers {
        let marker = format!(" {} ", worker.id);
        let starts: Vec<_> = m
            .events
            .iter()
            .filter(|e| e.action.contains(&marker))
            .take(3)
            .collect();
        let mut lane: Parts<'a> = vec![
            agent_mark(look, kind(&worker.provider), theme),
            ui::t(look, Role::Body, board::worker_name(worker)).into(),
        ];
        if starts.is_empty() {
            lane.push(ui::t(look, Role::Caption, "No starts recorded").into());
        }
        for event in starts.into_iter().rev() {
            let last = event.action.rsplit(' ').next().unwrap_or_default();
            lane.push(parts::start(look, format!("{} · {last}", clock(event.at))));
        }
        out.push(parts::wrapped(lane));
    }
}

pub(super) fn capacity<'a>(
    state: &MissionsState,
    m: &MissionView,
    theme: Theme,
    look: &Look,
    out: &mut Parts<'a>,
) {
    out.push(parts::part(look, "Model capacity"));
    let readings = snapshot(&state.readings);
    let now = chrono::Utc::now().timestamp_millis();
    let mut seen: Vec<&str> = Vec::new();
    for worker in &m.plan.workers {
        let provider = worker.provider.as_str();
        if seen.contains(&provider) {
            continue;
        }
        seen.push(provider);
        let limit = provider_limits(&readings, provider, now);
        let used = (limit.state == LimitState::Fresh)
            .then(|| {
                limit
                    .windows
                    .iter()
                    .map(|w| w.percent)
                    .fold(None::<f64>, |top, p| Some(top.map_or(p, |t| t.max(p))))
            })
            .flatten();
        let left = used.map(|used| (100.0 - used).max(0.0));
        out.push(
            row![
                agent_mark(look, kind(provider), theme),
                ui::t(look, Role::Body, worker.provider.clone()),
                Space::new().width(Length::Fill),
                ui::t(
                    look,
                    Role::Caption,
                    left.map_or_else(
                        || "No fresh reading".to_string(),
                        |left| format!("{}% left", left.floor())
                    )
                ),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center)
            .into(),
        );
        if let Some(left) = left {
            out.push(ui::bar(
                look,
                Some((left / 100.0) as f32),
                ui::BarSize::Md,
                ui::Level::Normal,
                false,
            ));
        }
    }
    let routing = if m.plan.allow_switch == Some(true) {
        "Automatic routing"
    } else {
        "Manual handoffs"
    };
    out.push(ui::wizard::hint(
        look,
        format!("{}% reserved · {routing}", m.plan.reserve),
    ));
}
