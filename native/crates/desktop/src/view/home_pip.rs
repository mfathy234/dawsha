//! The companion's card on Home: what it is doing, its counters for today, the colour line and its one speech bubble.

use crate::app::{App, HomeBoardMsg, Msg, PipMsg};
use crate::companion::Mood;
use crate::companion_prefs::Who;
use crate::home::CardGroups;
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role};
use crate::view::companion::{motion, pip, pip_for};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, stack, Space};
use iced::{Element, Length, Padding};
use std::time::Instant;

/// Narrower than this, Pip is drawn smaller and the bubble goes under the counters.
const ROOMY: f32 = 600.0;
/// A narrow card shorter than this has no room for the bubble under the counters.
const TALL: f32 = 272.0;
/// The head, the foot and the space around them when a note stands on the card.
const NOTE_AROUND: f32 = 120.0;

fn mood_words(who: Who, mood: Mood, working: usize) -> String {
    let word = match mood {
        Mood::Working => who.working_word(),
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
fn line(who: Who, groups: &CardGroups) -> (String, Option<usize>) {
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
        ([], [first, ..], _) => (who.watching_line(groups.working.len()), Some(first.pane)),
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
    let moving = motion(app);
    let mood = picture.mood;
    let coat = format!("{} · ", picture.coat.label());
    let shown = app.settings.companion;
    let today = chrono::Local::now().date_naive();
    let stats = app.settings.pip_stats.on(today);
    let streak = app.settings.pip_stats.streak_on(today);
    let who = app.settings.pip.who;
    let state = mood_words(who, mood, groups.working.len());
    let needs = mood == Mood::Waiting;
    let focus_until = app.settings.pip.focus_until;
    let state = if focus_until > 0 {
        let left = (focus_until - crate::services::now_millis()).max(0);
        format!("Focus · {}", crate::focus_timer::clock(left))
    } else {
        state
    };
    // What the floating Pip would say is said here while it sits this card out.
    let note = app.pip_life.note.clone().filter(|_| shown);
    let accent = app.settings.accent;
    // A card being dragged or introducing itself keeps the floating Pip; so does a card without Pip on it.
    let seated = shown && app.pip_ui.drag.get().is_none() && app.pip_ui.intro.is_none();
    let seat = app.pip_seated.clone();
    let (words, target) = line(who, groups);
    let body = iced::widget::responsive(move |size| {
        let roomy = size.width >= ROOMY;
        let head = row![
            dash::glow_heart(&look, who.pet_label(), Msg::PetPressed),
            ui::tc(&look, Role::DialogTitle, Ink::Anchor, who.name()),
            dash::glow_pill(&look, state.clone(), None, needs),
        ]
        .spacing(10)
        .align_y(Vertical::Center);
        // Only what happened today: a row of zeros says nothing.
        let days = if streak == 1 {
            "1 day".to_string()
        } else {
            format!("{streak} days")
        };
        let tiles = [
            ("Pets", stats.pets > 0, stats.pets.to_string()),
            ("Naps", stats.naps > 0, stats.naps.to_string()),
            ("Streak", streak > 0, days),
        ]
        .into_iter()
        .filter(|(_, any, _)| *any)
        .fold(
            row![].spacing(ui::tokens::SP2),
            |tiles, (name, _, count)| tiles.push(dash::glow_stat(&look, name, count)),
        );
        let cheers = (stats.cheers > 0).then(|| {
            column![
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::AnchorMuted,
                    who.cheered_label()
                ),
                ui::tc(&look, Role::MetricXl, Ink::Anchor, stats.cheers.to_string()),
            ]
        });
        let foot = row![
            ui::tc(&look, Role::Secondary, Ink::AnchorMuted, coat.clone()),
            dash::glow_link(
                &look,
                who.customize_label(),
                Msg::HomeBoard(HomeBoardMsg::CustomizePip)
            ),
        ];
        let bubble =
            container(ui::speech(&look, words.clone(), target.map(Msg::HomeOpen))).max_width(200.0);
        // Never two Pips: the card's own is drawn only once the floating one has given way.
        let art = |size: f32| -> Element<'static, Msg> {
            let art = mouse_area(pip(picture, moving, size)).on_right_press(Msg::Pip(PipMsg::Menu));
            if seated {
                ui::seat_take(&seat, art)
            } else {
                art.into()
            }
        };
        if let Some(note) = &note {
            let art_size = if roomy { 130.0 } else { 100.0 };
            // Pip stands beside what it says; the counters give way to the note.
            let width =
                (size.width - 36.0 - art_size - ui::tokens::SP2).clamp(0.0, super::pip_note::WIDTH);
            // The same light bubble as Pip's short words, in every theme.
            let light = Look::new(crate::theme::palette(
                crate::settings::Theme::DawshaDaylight,
                accent,
            ));
            let said = ui::scroll_fit(
                &look,
                super::pip_note::card(&light, note, width),
                (size.height - NOTE_AROUND).max(0.0),
            );
            // With something to say, the floating Pip leaves only when all of it can be read here.
            let said = if seated {
                ui::seat_mark(&seat, true, said)
            } else {
                said
            };
            let beside = row![said, Space::new().width(Length::Fill), art(art_size)]
                .spacing(ui::tokens::SP2);
            return column![head, beside, Space::new().height(Length::Fill), foot]
                .spacing(ui::tokens::SP2)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(18)
                .into();
        }
        // With nothing counted yet the bubble takes the counters' place.
        let bare = stats.cheers + stats.pets + stats.naps == 0 && streak == 0;
        let mut bubble = Some(bubble);
        let beside = if roomy { bubble.take() } else { None };
        let early = if bare { bubble.take() } else { None };
        let mut left = column![head, Space::new().height(Length::Fixed(10.0))]
            .push(cheers)
            .push(column![
                Space::new().height(Length::Fixed(ui::tokens::SP2)),
                tiles,
                Space::new().height(Length::Fixed(ui::tokens::SP2)),
            ])
            .push(early)
            .push(Space::new().height(Length::Fill))
            .push(foot);
        if size.height >= TALL {
            left = left.push(bubble.map(|bubble| {
                column![Space::new().height(Length::Fixed(ui::tokens::SP2)), bubble]
            }));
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
                container(art(art_size))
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
    let card = dash::glow_card(&look, !app.home.board.editing, body);
    if !seated || app.pip_life.note.is_some() {
        return card;
    }
    ui::seat_mark(&app.pip_seated, false, card)
}
