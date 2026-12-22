//! The top of the Home board: the utility header and the two anchor cards, Welcome and Pip.
//! Built only from the design system (`crate::ui`).

use crate::app::{App, Msg};
use crate::companion::Mood;
use crate::home::CardGroups;
use crate::home_limits::limit_cards;
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, BarSize, ChipSize, Ink, Kind, Level, Look, Role, Tile, Tone};
use crate::view::companion::{pip, pip_for};
use crate::view::home::Columns;
use chrono::Local;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length};
use std::time::Instant;

/// Height of the first row: four 64 px units and three 16 px gaps.
pub const ANCHOR_HEIGHT: f32 = 304.0;
/// Heights of Welcome and Pip when they are stacked, so the cards below stay in reach.
const WELCOME_STACKED: f32 = 264.0;
const PIP_STACKED: f32 = 176.0;

fn anchor_height(columns: Columns, stacked: f32) -> Length {
    Length::Fixed(if columns == Columns::Three {
        ANCHOR_HEIGHT
    } else {
        stacked
    })
}

fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=4 => "Working late",
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// The header row: the date, the counts by state and the clock. The greeting lives in Welcome.
pub(super) fn board_header(
    groups: &CardGroups,
    columns: Columns,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = Local::now();
    let count = |n: usize, word: &str, tone: Tone| -> Element<'static, Msg> {
        ui::chip(
            &look,
            if n > 0 { tone } else { Tone::Muted },
            format!("{n} {word}"),
        )
        .dot()
        .size(ChipSize::Lg)
        .into()
    };
    ui::hero_header(
        &look,
        None,
        now.format(if columns == Columns::One {
            "%a, %b %-d"
        } else {
            "%A, %B %-d"
        })
        .to_string(),
        vec![
            count(groups.needs.len(), "need you", Tone::Needs),
            count(groups.working.len(), "working", Tone::Accent),
            count(groups.done.len(), "done", Tone::Done),
            container(
                ui::t(&look, Role::Label, now.format("%H:%M").to_string()).color(look.p.text2),
            )
            .padding([0.0, ui::tokens::SP2])
            .into(),
        ],
    )
}

/// Welcome: the greeting, today's progress and the next thing to do.
pub(super) fn welcome_card(
    app: &App,
    groups: &CardGroups,
    columns: Columns,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    use chrono::Timelike;
    let total = groups.needs.len() + groups.working.len() + groups.idle.len() + groups.done.len();
    let state = if !groups.working.is_empty() {
        ui::chip(
            &look,
            Tone::OnDark,
            format!("{} working", groups.working.len()),
        )
        .dot()
    } else {
        ui::chip(&look, Tone::OnDark, "All quiet")
    };
    let title = row![
        ui::tc(
            &look,
            Role::Display,
            Ink::Anchor,
            greeting(Local::now().hour())
        ),
        state
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    let lead = app.panel.accounts.view.as_ref().and_then(|view| {
        limit_cards(view, now_millis())
            .into_iter()
            .find_map(|card| card.lead.map(|lead| (card.name, lead)))
    });
    let meter: Element<'static, Msg> = match lead {
        Some((name, lead)) => {
            let reset = if lead.reset.is_empty() {
                String::new()
            } else {
                format!(" · {}", lead.reset)
            };
            column![
                ui::bar(
                    &look,
                    Some(f32::from(lead.percent) / 100.0),
                    BarSize::Hero,
                    Level::of(f32::from(lead.percent) / 100.0),
                    true
                ),
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::AnchorMuted,
                    format!("{name} {} · {}%{reset}", lead.label, lead.percent)
                ),
            ]
            .spacing(ui::tokens::SP2)
            .width(Length::Fill)
            .into()
        }
        None => column![
            ui::bar(&look, None, BarSize::Hero, Level::Normal, true),
            ui::tc(
                &look,
                Role::Secondary,
                Ink::AnchorMuted,
                "No limit reading yet"
            )
        ]
        .spacing(ui::tokens::SP2)
        .width(Length::Fill)
        .into(),
    };
    let stat = ui::tile(
        &look,
        Tile::Anchor,
        row![
            column![
                row![
                    ui::tc(
                        &look,
                        Role::MetricXl,
                        Ink::Anchor,
                        groups.done.len().to_string()
                    ),
                    ui::tc(
                        &look,
                        Role::Body,
                        Ink::AnchorMuted,
                        format!("/ {total} done today")
                    )
                ]
                .spacing(6)
                .align_y(Vertical::Bottom),
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::AnchorMuted,
                    format!("{total} sessions")
                ),
            ]
            .spacing(ui::tokens::SP1),
            meter,
        ]
        .spacing(ui::tokens::SP5)
        .align_y(Vertical::Center),
    )
    .width(Length::Fill);
    let next: Element<'static, Msg> = match groups.needs.first() {
        Some(card) => ui::btn(&look, Kind::Inverse, "Go to what needs you")
            .on_press(Msg::HomeOpen(card.pane))
            .into(),
        None => ui::chip(&look, Tone::OnDark, "Nothing needs you right now").into(),
    };
    ui::anchor(
        &look,
        column![
            title,
            Space::new().height(Length::Fill),
            stat,
            Space::new().height(Length::Fill),
            next
        ]
        .spacing(ui::tokens::SP4),
    )
    .width(Length::FillPortion(7))
    .height(anchor_height(columns, WELCOME_STACKED))
    .into()
}

fn mood_words(mood: Mood, groups: &CardGroups) -> String {
    match mood {
        Mood::Working => format!("Watching · {} working", groups.working.len()),
        Mood::Waiting => "Calling you".to_string(),
        Mood::Sleeping => "Napping".to_string(),
        Mood::Idle => "Resting".to_string(),
    }
}

/// Pip: its state in words, the art at the end side and the one white speech bubble on the page.
pub(super) fn pip_anchor(
    app: &App,
    groups: &CardGroups,
    columns: Columns,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = Instant::now();
    let mood = app.companion.mood(now);
    let head = row![
        ui::tc(&look, Role::SectionTitle, Ink::Anchor, "Pip"),
        ui::chip(
            &look,
            if mood == Mood::Waiting {
                Tone::NeedsOnDark
            } else {
                Tone::OnDark
            },
            mood_words(mood, groups)
        )
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    let (words, target) = if let Some(card) = groups.needs.first() {
        (format!("“{}” needs you.", card.title), Some(card.pane))
    } else if let Some(card) = groups.working.first() {
        (format!("{} is moving along.", card.title), None)
    } else {
        (
            "All quiet. Start a session when you're ready.".to_string(),
            None,
        )
    };
    let bubble = ui::speech(&look, words, target.map(Msg::HomeOpen));
    let left = column![head, Space::new().height(Length::Fill), bubble]
        .spacing(ui::tokens::SP3)
        // The stack is as wide as this layer, and Pip sits at its end.
        .width(Length::Fill)
        .padding(iced::Padding {
            right: 150.0,
            ..iced::Padding::ZERO
        });
    let art = container(pip(pip_for(app, now), 130.0))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Center);
    ui::anchor(&look, stack![left, art])
        .width(Length::FillPortion(5))
        .height(anchor_height(columns, PIP_STACKED))
        .into()
}
