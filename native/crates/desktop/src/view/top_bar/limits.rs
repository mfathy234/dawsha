//! The usage rings and the account button of the top bar, from what was last read.

use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::theme::mark;
use crate::ui::account_pill::AVATAR;
use crate::ui::rings::{Stage, RING};
use crate::ui::tokens::{ICON_LG, SP1, SP2, SP3, SP_H};

use crate::ui::{self, Ink, Look, Role};
use iced::widget::{container, row};
use iced::{Alignment, Padding};

const PART_GAP: f32 = SP2 - SP_H;
/// The extra room between the two windows of one agent.
const WINDOW_GAP: f32 = SP_H * 2.0;

/// What stands beside each agent's mark. A narrow bar drops the emptier window first, then the words.
#[derive(Clone, Copy)]
pub(super) struct Parts {
    /// The window's short name and the used share stand beside its ring.
    pub words: bool,
    /// Both windows show, not only the fullest.
    pub both: bool,
}

/// The short name beside a ring.
fn short(name: &str) -> &'static str {
    let name = name.to_lowercase();
    if name.contains("week") || name == "w" {
        "W"
    } else if ["5h", "5-h", "5 h"].iter().any(|five| name.contains(five)) {
        "5h"
    } else if name.contains("day") {
        "Day"
    } else {
        ""
    }
}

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
    /// The windows drawn: both, or on a narrow bar the one closest to its end.
    fn shown(&self, parts: Parts) -> Vec<&Window> {
        if parts.both {
            self.windows.iter().collect()
        } else {
            let fullest = self.windows.iter().max_by_key(|w| w.percent);
            fullest.into_iter().collect()
        }
    }
}

fn whole(percent: f64) -> u8 {
    (0..=100u8)
        .find(|n| f64::from(*n) >= percent.round())
        .unwrap_or(100)
}

/// The agents with limits to show; none while nothing was read.
pub(in crate::view) fn usage(app: &App) -> Vec<Usage> {
    usage_on(app, None)
}

/// As [`usage`], with a Claude account's own limits in place of the main account's.
pub(in crate::view) fn usage_on(app: &App, account: Option<&str>) -> Vec<Usage> {
    let mut all = Vec::new();
    let claude = app.panel.accounts.view.as_ref().and_then(|view| {
        let mut rows = view.rows.iter();
        rows.find(|row| account.map_or(row.active, |id| row.id == id))
    });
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

/// The room at each side of a group inside its hover ground.
const RING_PAD: f32 = SP3 / 2.0;

/// The width the marks, rings, names and numbers take.
pub(super) fn width(all: &[Usage], parts: Parts) -> f32 {
    let one = |window: &Window| {
        let mut sum = PART_GAP + RING;
        if parts.words {
            let name = short(&window.name);
            if !name.is_empty() {
                sum += PART_GAP + ui::text_width(name, Role::Label, None);
            }
            let share = format!("{}%", window.percent);
            sum += PART_GAP + ui::text_width(&share, Role::Label, None);
        }
        sum
    };
    let groups: f32 = all
        .iter()
        .map(|usage| {
            let shown = usage.shown(parts);
            let between = WINDOW_GAP * shown.len().saturating_sub(1) as f32;
            ICON_LG + shown.into_iter().map(one).sum::<f32>() + between
        })
        .sum();
    groups + 2.0 * RING_PAD * all.len() as f32
}

/// One pressable group per agent: its mark, then its limits; pressing opens "Limits by agent".
pub(super) fn rings<'a>(
    app: &'a App,
    look: &Look,
    all: Vec<Usage>,
    parts: Parts,
) -> iced::Element<'a, Msg> {
    // The hover grounds stand side by side: their insides are the gap between the groups.
    let mut strip = row![];
    for usage in all {
        let (letter, bg, fg) = mark(usage.agent, app.settings.theme);
        let mut group = row![ui::mark(look, letter, bg, fg, ICON_LG)]
            .spacing(PART_GAP)
            .align_y(Alignment::Center);
        for (at, window) in usage.shown(parts).into_iter().enumerate() {
            let mut one = row![ui::rings::ring(look, window.percent, window.stage)]
                .spacing(PART_GAP)
                .align_y(Alignment::Center);
            if parts.words {
                let name = short(&window.name);
                if !name.is_empty() {
                    one = one.push(ui::line(look, Role::Secondary, Ink::Text2, name));
                }
                one = one.push(ui::rings::ring_percent(look, window.percent, window.stage));
            }
            let left = if at == 0 { 0.0 } else { WINDOW_GAP };
            group = group.push(container(one).padding(Padding::ZERO.left(left)));
        }
        let mut tip = usage.agent.label().to_string();
        for window in &usage.windows {
            tip.push_str(&format!(" · {} {}%", window.name, window.percent));
        }
        let face = ui::press::press(group)
            .padding(Padding::from([SP1, RING_PAD]))
            .on_press(Msg::ToggleLimits)
            .lit_while(look, app.show_limits);
        strip = strip.push(ui::tip_on(look, face, tip));
    }
    strip.align_y(Alignment::Center).into()
}

/// The active Claude account as the bar shows it.
pub(super) struct Face {
    pub name: String,
    pub face: crate::accounts_view::Face,
}

/// The active Claude account, when one is signed in and Settings show it on the main screen.
pub(super) fn face(app: &App) -> Option<Face> {
    if !app.settings.account_settings.show_in_topbar {
        return None;
    }
    let view = app.panel.accounts.view.as_ref()?;
    let row = view.rows.iter().find(|row| row.active)?;
    Some(Face {
        name: ui::fit_text(row.short_name(), 22),
        face: row.face(),
    })
}

/// The width of the account button.
pub(super) const FACE: f32 = AVATAR;

/// The account's round initial; its name is in the tooltip and pressing opens the limits.
pub(super) fn account_button<'a>(look: &Look, face: &Face, open: bool) -> iced::Element<'a, Msg> {
    let tint = ui::account_tint(look, &face.face.color);
    let initials = face.face.initials.clone();
    let button = ui::account_pill(look, initials, tint, open, Msg::ToggleLimits);
    ui::tip_on(look, button, format!("Claude account: {}", face.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts_view::{AccountRow, AccountsView, LimitBar};

    #[test]
    fn a_session_on_its_own_account_is_shown_that_accounts_limits() {
        let row = |id: &str, active, percent| AccountRow {
            id: id.into(),
            name: id.into(),
            label: id.into(),
            email: format!("{id}@example.test"),
            plan: None,
            organization: None,
            age: None,
            color: "blue".into(),
            active,
            enabled: true,
            needs_login: false,
            limits: vec![LimitBar {
                label: "Weekly".into(),
                percent,
                reset: String::new(),
                resets_at: None,
            }],
        };
        let mut app = App::new(None, String::new(), crate::settings::Settings::default());
        app.panel.accounts.view = Some(AccountsView {
            rows: vec![row("work", true, 27.0), row("home", false, 66.0)],
            ..AccountsView::default()
        });
        let used = |account| usage_on(&app, account)[0].windows[0].percent;
        assert_eq!((used(None), used(Some("home"))), (27, 66));
    }
}
