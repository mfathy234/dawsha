//! Pip's card on Home: what it is doing, its counters for today, the colour line and its one speech bubble.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::companion::Mood;
use crate::home::CardGroups;
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role};
use crate::view::companion::{pip, pip_for};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length, Padding};
use std::time::Instant;

/// Narrower than this, Pip is drawn smaller and the bubble goes under the counters.
const ROOMY: f32 = 600.0;
/// A narrow card shorter than this has no room for the bubble under the counters.
const TALL: f32 = 272.0;

fn mood_words(mood: Mood, working: usize) -> String {
    let word = match mood {
        Mood::Working => "Watching",
        Mood::Waiting => "Calling you",
        Mood::Sleeping => "Napping",
        Mood::Idle => "Resting",
    };
    match working {
        0 => word.to_string(),
        1 => format!("{word} · 1 agent working"),
        many => format!("{word} · {many} agents working"),
    }
}

/// What the bubble says, and the session it opens.
fn line(groups: &CardGroups) -> (String, Option<usize>) {
    let named = |title: &str| ui::joined(&ui::fit_text(title, 28));
    match (
        groups.needs.as_slice(),
        groups.working.as_slice(),
        groups.done.as_slice(),
    ) {
        ([one], _, _) => (format!("{} needs you.", named(&one.title)), Some(one.pane)),
        ([first, rest @ ..], _, _) => (
            format!("{} and {} more need you.", named(&first.title), rest.len()),
            Some(first.pane),
        ),
        ([], [one], _) => (
            format!("{} is moving along.", named(&one.title)),
            Some(one.pane),
        ),
        ([], [first, ..], _) => (
            format!("{} agents are on it. I am watching.", groups.working.len()),
            Some(first.pane),
        ),
        ([], [], [one]) => (format!("{} finished.", named(&one.title)), Some(one.pane)),
        ([], [], [first, ..]) => (
            format!("{} sessions finished.", groups.done.len()),
            Some(first.pane),
        ),
        ([], [], []) if groups.is_empty() => ("Nothing running. Nap time.".to_string(), None),
        _ => ("All quiet. Start something?".to_string(), None),
    }
}

pub(super) fn pip_card(app: &App, groups: &CardGroups, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = Instant::now();
    let picture = pip_for(app, now);
    let mood = picture.mood;
    let coat = format!("{} · ", picture.coat.label());
    let shown = app.settings.companion;
    let today = chrono::Local::now().date_naive();
    let stats = app.settings.pip_stats.on(today);
    let streak = app.settings.pip_stats.streak_on(today);
    let state = mood_words(mood, groups.working.len());
    let needs = mood == Mood::Waiting;
    let (words, target) = line(groups);
    let body = iced::widget::responsive(move |size| {
        let roomy = size.width >= ROOMY;
        let head = row![
            dash::glow_heart(&look, "Pet Pip", Msg::PetPressed),
            ui::tc(&look, Role::DialogTitle, Ink::Anchor, "Pip"),
            dash::glow_pill(&look, state.clone(), None, needs),
        ]
        .spacing(10)
        .align_y(Vertical::Center);
        let tiles = row![
            dash::glow_stat(&look, "Pets", stats.pets.to_string()),
            dash::glow_stat(&look, "Naps", stats.naps.to_string()),
            dash::glow_stat(
                &look,
                "Streak",
                if streak == 1 {
                    "1 day".to_string()
                } else {
                    format!("{streak} days")
                }
            ),
        ]
        .spacing(ui::tokens::SP2);
        let foot = row![
            ui::tc(&look, Role::Secondary, Ink::AnchorMuted, coat.clone()),
            dash::glow_link(
                &look,
                "Customize Pip",
                Msg::HomeBoard(HomeBoardMsg::CustomizePip)
            ),
        ];
        let bubble =
            container(ui::speech(&look, words.clone(), target.map(Msg::HomeOpen))).max_width(200.0);
        let mut left = column![
            head,
            Space::new().height(Length::Fixed(10.0)),
            ui::tc(
                &look,
                Role::Secondary,
                Ink::AnchorMuted,
                "Sessions Pip cheered today"
            ),
            ui::tc(&look, Role::MetricXl, Ink::Anchor, stats.cheers.to_string()),
            Space::new().height(Length::Fixed(ui::tokens::SP2)),
            tiles,
            Space::new().height(Length::Fixed(ui::tokens::SP2)),
            Space::new().height(Length::Fill),
            foot,
        ];
        let mut beside = None;
        if roomy {
            beside = Some(bubble);
        } else if size.height >= TALL {
            left = left
                .push(Space::new().height(Length::Fixed(ui::tokens::SP2)))
                .push(bubble);
        }
        let art_size = if roomy { 130.0 } else { 100.0 };
        let left = left
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                right: art_size + ui::tokens::SP5,
                ..Padding::new(18.0)
            });
        let mut layers = stack![left];
        // On a wide card the bubble stands beside Pip, as if Pip says it.
        if let Some(bubble) = beside {
            layers = layers.push(
                container(bubble)
                    .width(Length::Fill)
                    .padding(Padding {
                        top: 62.0,
                        right: 150.0 + ui::tokens::SP2,
                        ..Padding::ZERO
                    })
                    .align_x(Horizontal::Right),
            );
        }
        if shown {
            layers = layers.push(
                container(pip(picture, art_size))
                    .width(Length::Fill)
                    .padding(Padding {
                        top: 44.0,
                        right: ui::tokens::SP3,
                        ..Padding::ZERO
                    })
                    .align_x(Horizontal::Right),
            );
        }
        layers.into()
    });
    dash::glow_card(&look, !app.home.board.editing, body)
}
