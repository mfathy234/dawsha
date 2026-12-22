//! The usage rings and the account button of the top bar, from what was last read.

use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::panel::PanelTab;
use crate::ui::rings::{Stage, RING, RING_SMALL};
use crate::ui::tokens::{ICON_XL, SP1, SP2};
use crate::ui::{self, Look, Role};

/// One limit window: the ring's letters, the window's name and the used share.
pub(super) struct Window {
    letters: &'static str,
    name: String,
    percent: u8,
    stage: Stage,
}

impl Window {
    fn new(label: &str, percent: f64) -> Self {
        Self {
            letters: letters(label),
            name: label.to_string(),
            percent: whole(percent),
            stage: Stage::of(percent),
        }
    }
}

/// One agent's limit windows.
pub(super) struct Usage {
    pub agent: Agent,
    pub windows: Vec<Window>,
}

impl Usage {
    /// The windows drawn: all of them, or only the fullest on a narrow bar.
    fn shown(&self, compact: bool) -> Vec<&Window> {
        if compact {
            self.windows
                .iter()
                .max_by_key(|w| w.percent)
                .into_iter()
                .collect()
        } else {
            self.windows.iter().collect()
        }
    }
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
                .map(|bar| Window::new(&bar.label, bar.percent))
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
                        .map(|w| Window::new(&w.label, w.percent))
                        .collect(),
                });
            }
        }
    }
    all.retain(|usage| !usage.windows.is_empty());
    all
}

/// The width the rings and their numbers take.
pub(super) fn width(all: &[Usage], compact: bool, marks: bool) -> f32 {
    let ring = if compact { RING_SMALL } else { RING };
    let groups: f32 = all
        .iter()
        .map(|usage| {
            let windows: f32 = usage
                .shown(compact)
                .iter()
                .map(|w| {
                    let words = format!("{}%", w.percent);
                    ring + SP1 + ui::text_width(&words, Role::Label, None) + 2.0 * SP1
                })
                .sum();
            let mark = if marks { ICON_XL + SP1 } else { 0.0 };
            mark + windows
        })
        .sum();
    groups + SP2 * all.len().saturating_sub(1) as f32
}

/// One pressable group of rings per agent; pressing opens the side panel's accounts.
pub(super) fn rings<'a>(
    app: &'a App,
    look: &Look,
    all: Vec<Usage>,
    compact: bool,
    marks: bool,
) -> iced::Element<'a, Msg> {
    let mut strip = iced::widget::row![].spacing(SP2);
    for usage in all {
        let mut group = iced::widget::row![]
            .spacing(SP1)
            .align_y(iced::Alignment::Center);
        if marks {
            group = group.push(super::super::home_marks::agent_mark(
                look,
                usage.agent,
                app.settings.theme,
            ));
        }
        let mut numbers = iced::widget::row![]
            .spacing(SP2)
            .align_y(iced::Alignment::Center);
        for window in usage.shown(compact) {
            let letters = (!compact).then_some(window.letters);
            numbers = numbers.push(
                iced::widget::row![
                    ui::rings::ring(look, window.percent, window.stage, letters),
                    ui::rings::ring_percent(look, window.percent, window.stage),
                ]
                .spacing(SP1)
                .align_y(iced::Alignment::Center),
            );
        }
        let mut tip = usage.agent.label().to_string();
        for window in &usage.windows {
            tip.push_str(&format!(" · {} {}%", window.name, window.percent));
        }
        let face = ui::press::press(group.push(numbers))
            .padding(iced::Padding::from([2.0, 0.0]))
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
