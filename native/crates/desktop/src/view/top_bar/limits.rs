//! The usage rings and the account button of the top bar, from what was last read.

use crate::app::pages::PageMsg;
use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Layout, Msg};
use crate::pane::Kind as Agent;
use crate::panel::PanelTab;
use crate::theme::Palette;
use crate::ui::rings::{Stage, RING, RING_SMALL};
use crate::ui::tokens::{ICON_XL, SP1, SP2, SP3};
use crate::ui::{self, Anchor, BarSize, Ink, Kind, Level, Look, Role, Size};
use iced::widget::{column, container, row, Space};
use iced::Length;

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
            .on_press(Msg::Page(PageMsg::ToggleLimits));
        strip = strip.push(ui::tip_on(look, face, tip));
    }
    strip.align_y(iced::Alignment::Center).into()
}

const POPOVER: f32 = 340.0;

/// The list of limits by agent under the rings, with the way to the Usage page.
pub(in crate::view) fn popover(app: &App, p: Palette) -> iced::Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![ui::t(&look, Role::CardTitle, "Limits by agent")].spacing(SP3);
    for usage in usage(app) {
        let head = row![
            super::super::home_marks::agent_mark(&look, usage.agent, app.settings.theme),
            ui::t(&look, Role::Label, usage.agent.label()),
        ]
        .spacing(SP2)
        .align_y(iced::Alignment::Center);
        let mut section = column![head].spacing(SP2);
        for window in &usage.windows {
            let used = f32::from(window.percent) / 100.0;
            section = section.push(
                column![
                    row![
                        container(ui::line(
                            &look,
                            Role::Secondary,
                            Ink::Text2,
                            window.name.clone()
                        ))
                        .width(Length::Fill),
                        ui::line(
                            &look,
                            Role::Secondary,
                            Ink::Text,
                            format!("{}%", window.percent)
                        ),
                    ],
                    ui::bar(&look, Some(used), BarSize::Sm, Level::of(used), false),
                ]
                .spacing(SP1),
            );
        }
        body = body.push(section);
    }
    let foot = row![
        ui::btn(&look, Kind::Ghost, "Accounts")
            .size(Size::Sm)
            .on_press(Msg::Sidebar(SidebarMsg::ShowPanel(PanelTab::Accounts))),
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, "Open Usage")
            .size(Size::Sm)
            .on_press(Msg::SetLayout(Layout::Usage)),
    ];
    let content = container(body.push(foot)).padding(SP3);
    ui::popup_layer(
        ui::menu(&look, POPOVER, vec![content.into()]),
        Anchor::TopEnd(SP3),
        Msg::Page(PageMsg::ToggleLimits),
    )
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
