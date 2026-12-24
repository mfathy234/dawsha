//! The usage rings and the account button of the top bar, from what was last read.

use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::theme::mark;
use crate::ui::account_pill::AVATAR;
use crate::ui::rings::{Stage, RING};
use crate::ui::tokens::{ICON_LG, SP2, SP3, SP_H};

const PART_GAP: f32 = SP2 - SP_H;
use crate::ui::{self, Look, Role};
use iced::widget::row;
use iced::{Alignment, Padding};

/// One limit window: its name and the used share.
pub(in crate::view) struct Window {
    pub name: String,
    pub percent: u8,
    stage: Stage,
}

impl Window {
    fn new(label: &str, percent: f64) -> Self {
        Self {
            name: label.to_string(),
            percent: whole(percent),
            stage: Stage::of(percent),
        }
    }
}

/// One agent's limit windows.
pub(in crate::view) struct Usage {
    pub agent: Agent,
    pub windows: Vec<Window>,
}

impl Usage {
    /// The window drawn: the one closest to its end. The menu under it has them all.
    fn shown(&self) -> Option<&Window> {
        self.windows.iter().max_by_key(|w| w.percent)
    }
}

fn whole(percent: f64) -> u8 {
    (0..=100u8)
        .find(|n| f64::from(*n) >= percent.round())
        .unwrap_or(100)
}

/// The agents with limits to show; none while nothing was read.
pub(in crate::view) fn usage(app: &App) -> Vec<Usage> {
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

/// The width the marks, rings and numbers take; `percent` adds the numbers.
pub(super) fn width(all: &[Usage], percent: bool) -> f32 {
    let groups: f32 = all
        .iter()
        .filter_map(Usage::shown)
        .map(|window| {
            let words = format!("{}%", window.percent);
            let number = if percent {
                PART_GAP + ui::text_width(&words, Role::Label, None)
            } else {
                0.0
            };
            ICON_LG + PART_GAP + RING + number
        })
        .sum();
    groups + SP3 * all.len().saturating_sub(1) as f32
}

/// One pressable group per agent: its mark, then its fullest limit; pressing opens "Limits by agent".
pub(super) fn rings<'a>(
    app: &'a App,
    look: &Look,
    all: Vec<Usage>,
    percent: bool,
) -> iced::Element<'a, Msg> {
    let mut strip = row![].spacing(SP3);
    for usage in all {
        let Some(window) = usage.shown() else {
            continue;
        };
        let (letter, bg, fg) = mark(usage.agent, app.settings.theme);
        let mut group = row![
            ui::mark(look, letter, bg, fg, ICON_LG),
            ui::rings::ring(look, window.percent, window.stage)
        ]
        .spacing(PART_GAP)
        .align_y(Alignment::Center);
        if percent {
            group = group.push(ui::rings::ring_percent(look, window.percent, window.stage));
        }
        let mut tip = usage.agent.label().to_string();
        for window in &usage.windows {
            tip.push_str(&format!(" · {} {}%", window.name, window.percent));
        }
        let face = ui::press::press(group)
            .padding(Padding::from([2.0, 0.0]))
            .on_press(Msg::ToggleLimits);
        strip = strip.push(ui::tip_on(look, face, tip));
    }
    strip.align_y(Alignment::Center).into()
}

/// The active Claude account as the bar shows it.
pub(super) struct Face {
    pub name: String,
    color: String,
}

/// The active Claude account, when one is signed in and Settings show it on the main screen.
pub(super) fn face(app: &App) -> Option<Face> {
    if !app.settings.account_settings.show_in_topbar {
        return None;
    }
    let view = app.panel.accounts.view.as_ref()?;
    let row = view.rows.iter().find(|row| row.active)?;
    let label = row.label.trim();
    let name = if label.is_empty() {
        row.email.split('@').next().unwrap_or_default()
    } else {
        label
    };
    let name = if name.is_empty() { &row.name } else { name };
    Some(Face {
        name: ui::fit_text(name, 22),
        color: row.color.clone(),
    })
}

/// The width of the account button.
pub(super) const FACE: f32 = AVATAR;

/// The account's round initial; its name is in the tooltip and pressing opens the limits.
pub(super) fn account_button<'a>(look: &Look, face: &Face, open: bool) -> iced::Element<'a, Msg> {
    let tint = ui::account_tint(look, &face.color);
    let initials = ui::chip::initials(&face.name);
    let button = ui::account_pill(look, initials, tint, open, Msg::ToggleLimits);
    ui::tip_on(look, button, format!("Claude account: {}", face.name))
}
