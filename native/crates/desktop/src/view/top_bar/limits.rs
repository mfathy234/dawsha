//! The usage rings and the account button of the top bar, from what was last read.

use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::panel::PanelTab;
use crate::ui::{self, Look};

/// One agent's limit windows: the ring's letters, the window's name and the used share.
pub(super) struct Usage {
    pub agent: Agent,
    pub windows: Vec<(&'static str, String, u8)>,
}

fn whole(percent: f64) -> u8 {
    (0..=100u8)
        .find(|n| f64::from(*n) >= percent.round())
        .unwrap_or(100)
}

fn letters(name: &str) -> &'static str {
    if name.contains('5') {
        "5h"
    } else {
        "W"
    }
}

/// The agents with limits to show; none while nothing was read.
pub(super) fn usage(app: &App) -> Vec<Usage> {
    let mut all = Vec::new();
    let claude = app
        .panel
        .accounts
        .view
        .as_ref()
        .and_then(|view| view.rows.iter().find(|row| row.active));
    if let Some(row) = claude {
        all.push(Usage {
            agent: Agent::Claude,
            windows: row
                .limits
                .iter()
                .take(2)
                .map(|bar| (letters(&bar.label), bar.label.clone(), whole(bar.percent)))
                .collect(),
        });
    }
    if let Some(known) = app.other_limits.known.as_ref() {
        for (agent, entry) in [
            (Agent::Codex, &known.codex),
            (Agent::Antigravity, &known.agy),
        ] {
            if let Some(entry) = entry {
                all.push(Usage {
                    agent,
                    windows: entry
                        .windows
                        .iter()
                        .take(2)
                        .map(|w| (letters(&w.label), w.label.clone(), whole(w.percent)))
                        .collect(),
                });
            }
        }
    }
    all.retain(|usage| !usage.windows.is_empty());
    all
}

/// The width the rings take.
pub(super) fn width(all: &[Usage]) -> f32 {
    all.iter()
        .map(|usage| 36.0 + usage.windows.len() as f32 * (ui::rings::RING + 4.0))
        .sum()
}

/// One pressable group of rings per agent; pressing opens the side panel's accounts.
pub(super) fn rings<'a>(app: &'a App, look: &Look, all: Vec<Usage>) -> iced::Element<'a, Msg> {
    let mut strip = iced::widget::row![].spacing(ui::tokens::SP1);
    for usage in all {
        let mut group = iced::widget::row![super::super::home_marks::agent_mark(
            look,
            usage.agent,
            app.settings.theme
        )]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
        let mut tip = usage.agent.label().to_string();
        for (letters, name, percent) in usage.windows {
            group = group.push(ui::rings::ring(look, percent, letters));
            tip.push_str(&format!(" · {name} {percent}%"));
        }
        let face = ui::press::press(group)
            .padding(iced::Padding::from([2.0, ui::tokens::SP1]))
            .on_press(Msg::Sidebar(SidebarMsg::ShowPanel(PanelTab::Accounts)));
        strip = strip.push(ui::tip_on(look, face, tip));
    }
    strip.align_y(iced::Alignment::Center).into()
}

/// The active Claude account's name, when one is signed in and Settings show it on the main screen.
pub(super) fn account(app: &App) -> Option<String> {
    if !app.settings.account_settings.show_in_topbar {
        return None;
    }
    let view = app.panel.accounts.view.as_ref()?;
    view.rows
        .iter()
        .find(|row| row.active)
        .map(|row| ui::fit_text(&row.name, 14))
}
