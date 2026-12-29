//! The companion on Home, at the hero's right: what it says, its counters for today and its picture.

use crate::app::{App, Msg, PipMsg};
use crate::companion_prefs::Who;
use crate::home::CardGroups;
use crate::pip_stats::PipStats;
use crate::theme::Palette;
use crate::ui::{self, dash, Look};
use crate::view::companion::{together, wide};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, Column, Space};
use iced::{Element, Length, Padding};
use std::time::Instant;

use super::home_edit::remove_tool;

/// The chips' column and the picture, beside each other.
const CHIPS: f32 = 152.0;
const ART_WIDE: f32 = 176.0;
const ART_TALL: f32 = 128.0;
const ART_ROW: f32 = 96.0;
/// The size of each of two against that of one.
const PAIR_SIZE: f32 = 0.7;
const NOTE_TALL: f32 = 240.0;
/// The most of a note shown before it scrolls.
const NOTE_HEIGHT: f32 = 200.0;
/// The space under the bubble and chips, which lifts them off the cards.
const LIFT: f32 = 40.0;

/// How the companion stands: its words beside it in the hero, over it, or in one low row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PetForm {
    Wide,
    Tall,
    Row,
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

/// "2 pets · 1 nap · 3 day streak": only what happened, for a row of zeros says nothing.
fn counted(stats: PipStats, streak: u32) -> Option<String> {
    let many = |count: u32, word: &str| {
        (count > 0).then(|| format!("{count} {word}{}", if count == 1 { "" } else { "s" }))
    };
    let words: Vec<String> = [
        many(stats.pets, "pet"),
        many(stats.naps, "nap"),
        (streak > 0).then(|| format!("{streak} day streak")),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!words.is_empty()).then(|| words.join(" · "))
}

/// The heart chip, which pets the companion, then the day's counters and a running focus block.
fn chips(app: &App, look: &Look, align: Horizontal) -> Element<'static, Msg> {
    let who = app.settings.pip.who;
    let today = chrono::Local::now().date_naive();
    let stats = app.settings.pip_stats.on(today);
    let streak = app.settings.pip_stats.streak_on(today);
    let cheered = ui::tip_on(
        look,
        dash::hero_chip(
            look,
            format!("♥ Cheered {} today", stats.cheers),
            Some(Msg::PetPressed),
        ),
        who.pet_label(),
    );
    let focus_until = app.settings.pip.focus_until;
    let focus = (focus_until > 0).then(|| {
        let left = (focus_until - crate::services::now_millis()).max(0);
        let words = format!("Focus · {}", crate::focus_timer::clock(left));
        dash::hero_chip(look, words, None)
    });
    Column::new()
        .push(cheered)
        .push(counted(stats, streak).map(|words| dash::hero_chip(look, words, None)))
        .push(focus)
        .spacing(ui::tokens::SP2)
        .align_x(align)
        .into()
}

/// The companion's picture. It takes the floating one's place only while it is in view itself.
fn art(app: &App, size: f32, mark: bool) -> Element<'static, Msg> {
    let art =
        mouse_area(together(app, size, Instant::now())).on_right_press(Msg::Pip(PipMsg::Menu));
    // A companion being dragged or introducing itself keeps floating.
    let seated = app.pip_ui.drag.get().is_none() && app.pip_ui.intro.is_none();
    if !seated {
        return art.into();
    }
    let art = ui::seat_take(&app.pip_seated, art);
    if mark {
        ui::seat_mark(&app.pip_seated, false, art)
    } else {
        art
    }
}

/// The companion's part of the hero and how wide it is.
pub(super) fn companion(
    app: &App,
    groups: &CardGroups,
    form: PetForm,
    width: f32,
    p: Palette,
) -> (Element<'static, Msg>, f32) {
    let look = Look::new(p);
    let shown = app.settings.companion;
    let who = app.settings.pip.who;
    let art_size = match form {
        PetForm::Wide => ART_WIDE,
        PetForm::Tall => ART_TALL,
        PetForm::Row => ART_ROW,
    };
    // Two are a little smaller, so the words beside them keep their room.
    let art_size = if app.settings.pip.with.is_some() {
        art_size * PAIR_SIZE
    } else {
        art_size
    };
    let art_wide = wide(app, art_size);
    // What the floating companion would say is said here while it sits this part out.
    let note = app.pip_life.note.clone().filter(|_| shown);
    let align = match form {
        PetForm::Tall => Horizontal::Center,
        _ => Horizontal::Right,
    };
    let (said, said_width) = match &note {
        Some(note) => {
            let room = match form {
                PetForm::Wide => super::pip_note::WIDTH,
                PetForm::Tall => NOTE_TALL,
                PetForm::Row => {
                    (width - art_wide - ui::tokens::SP2).clamp(0.0, super::pip_note::WIDTH)
                }
            };
            // The same light bubble as the companion's short words, in every theme.
            let light = Look::new(crate::theme::palette(
                crate::settings::Theme::DawshaDaylight,
                app.settings.accent,
            ));
            let card = ui::scroll_fit(
                &look,
                super::pip_note::card(&light, note, room),
                NOTE_HEIGHT,
            );
            // With something to say, the floating one leaves only when all of it can be read here.
            let seated = app.pip_ui.drag.get().is_none() && app.pip_ui.intro.is_none();
            let card = if seated {
                ui::seat_mark(&app.pip_seated, true, card)
            } else {
                card
            };
            (card, room)
        }
        None => {
            let (words, target) = line(who, groups);
            let bubble = dash::hero_bubble(&look, words, target.map(Msg::HomeOpen));
            let said = column![bubble, chips(app, &look, align)]
                .spacing(ui::tokens::SP4)
                .align_x(align);
            (said.into(), CHIPS)
        }
    };
    let picture = shown.then(|| art(app, art_size, note.is_none()));
    let remove = app.home.board.editing.then(|| remove_tool("pip", who, p));
    let taken = match form {
        PetForm::Tall => said_width.max(art_wide),
        _ => said_width + ui::tokens::SP2 + art_wide,
    };
    let content: Element<'static, Msg> = match form {
        PetForm::Tall => column![]
            .push(remove)
            .push(said)
            .push(picture)
            .spacing(ui::tokens::SP2)
            .width(Length::Fixed(taken))
            .align_x(Horizontal::Center)
            .into(),
        PetForm::Wide => column![]
            .push(remove)
            .push(
                row![container(said)
                    .width(Length::Fill)
                    .padding(Padding::ZERO.bottom(LIFT))
                    .align_x(Horizontal::Right),]
                .push(picture)
                .spacing(ui::tokens::SP2)
                .align_y(Vertical::Bottom),
            )
            .width(Length::Fixed(taken))
            .align_x(Horizontal::Right)
            .into(),
        PetForm::Row => row![Space::new().width(Length::Fill)]
            .push(remove)
            .push(container(said).padding(Padding::ZERO.bottom(ui::tokens::SP2)))
            .push(picture)
            .spacing(ui::tokens::SP2)
            .width(Length::Fill)
            .align_y(Vertical::Bottom)
            .into(),
    };
    (content, taken)
}
