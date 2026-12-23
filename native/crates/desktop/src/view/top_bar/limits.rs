//! The usage rings and the account button of the top bar, from what was last read.

use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::theme::mark;
use crate::ui::account_pill::{AVATAR, CHEVRON, PILL_GAP, PILL_PAD};
use crate::ui::rings::{Stage, RING};
use crate::ui::tokens::{ICON_MD, SP1, SP3};
use crate::ui::{self, Look, Role};
use iced::widget::row;
use iced::{Alignment, Padding};

/// What stands beside each agent's mark. A narrow bar drops the numbers first, then every window but the fullest.
#[derive(Clone, Copy)]
pub(super) struct Parts {
    pub percent: bool,
    pub both: bool,
}

/// One limit window: the ring's letters, the window's name and the used share.
pub(in crate::view) struct Window {
    letters: &'static str,
    pub name: String,
    pub percent: u8,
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
pub(in crate::view) struct Usage {
    pub agent: Agent,
    pub windows: Vec<Window>,
}

impl Usage {
    /// The windows drawn: all of them, or only the fullest on a narrow bar.
    fn shown(&self, both: bool) -> Vec<&Window> {
        if both {
            self.windows.iter().collect()
        } else {
            self.windows
                .iter()
                .max_by_key(|w| w.percent)
                .into_iter()
                .collect()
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

/// The width the marks, rings and numbers take.
pub(super) fn width(all: &[Usage], parts: Parts) -> f32 {
    let groups: f32 = all
        .iter()
        .map(|usage| {
            let shown = usage.shown(parts.both);
            let windows: f32 = shown
                .iter()
                .map(|w| {
                    let words = format!("{}%", w.percent);
                    let number = if parts.percent {
                        SP1 + ui::text_width(&words, Role::Label, None)
                    } else {
                        0.0
                    };
                    RING + number
                })
                .sum();
            ICON_MD + SP1 + windows + gap(parts) * shown.len().saturating_sub(1) as f32
        })
        .sum();
    groups + SP3 * all.len().saturating_sub(1) as f32
}

/// The room between two windows of one agent; a number keeps a little more before the next ring.
fn gap(parts: Parts) -> f32 {
    if parts.percent {
        2.0 * SP1
    } else {
        SP1
    }
}

/// One pressable group per agent: its mark, then its rings; pressing opens "Limits by agent".
pub(super) fn rings<'a>(
    app: &'a App,
    look: &Look,
    all: Vec<Usage>,
    parts: Parts,
) -> iced::Element<'a, Msg> {
    let mut strip = row![].spacing(SP3);
    for usage in all {
        let (letter, bg, fg) = mark(usage.agent, app.settings.theme);
        let mut numbers = row![].spacing(gap(parts)).align_y(Alignment::Center);
        for window in usage.shown(parts.both) {
            let mut one = row![ui::rings::ring(
                look,
                window.percent,
                window.stage,
                Some(window.letters)
            )]
            .spacing(SP1)
            .align_y(Alignment::Center);
            if parts.percent {
                one = one.push(ui::rings::ring_percent(look, window.percent, window.stage));
            }
            numbers = numbers.push(one);
        }
        let group = row![ui::mark(look, letter, bg, fg, ICON_MD), numbers]
            .spacing(SP1)
            .align_y(Alignment::Center);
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

/// The width of the account button, with or without its name.
pub(super) fn face_width(face: &Face, named: bool) -> f32 {
    let base = AVATAR + 2.0 * PILL_PAD;
    if named {
        base + ui::text_width(&face.name, Role::Body, None) + 2.0 * PILL_GAP + CHEVRON + PILL_PAD
    } else {
        base
    }
}

/// The account's round initial, with its name and a chevron when there is room; pressing opens the limits.
pub(super) fn account_button<'a>(
    look: &Look,
    face: Face,
    named: bool,
    open: bool,
) -> iced::Element<'a, Msg> {
    let tint = ui::account_tint(look, &face.color);
    let initials = ui::chip::initials(&face.name);
    let tip = format!("Claude account: {}", face.name);
    let name = named.then_some(face.name);
    let button = ui::account_pill(look, initials, tint, name, open, Msg::ToggleLimits);
    ui::tip_on(look, button, tip)
}
