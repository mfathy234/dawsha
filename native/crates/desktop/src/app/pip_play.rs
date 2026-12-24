//! Starts and ends the companion's gestures. Nothing starts, and a running one stops, with reduced motion, in quiet
//! hours, while the window is hidden or while the companion is in the hand, on a walk or calling.

use super::pip_life::burst;
use super::App;
use crate::companion::Mood;
use crate::companion_prefs::{minute_of_day, Who};
use crate::gesture::Gesture;
use crate::pip_life::{Note, NoteKind, CHEER_FOR};
use chrono::Timelike;
use std::time::{Duration, Instant};

/// How long after the toy is thrown the hearts come.
const PLAY_HEARTS_AFTER: Duration = Duration::from_millis(2200);

/// Whether anything of the companion may move now.
pub(crate) fn may_move(app: &App) -> bool {
    let shown = app.window_visible || app.mini_window.is_some();
    app.settings.companion
        && shown
        && app.settings.pip.reacts
        && !app.reduced_motion
        && !crate::ui::motion::reduced()
        && !app.settings.pip.quiet_at(minute_of_day())
}

fn in_hand(app: &App) -> bool {
    app.pip_ui.drag.is_some() || app.pip_ui.menu.is_some() || app.pip_life.walk.is_some()
}

/// Starts `gesture` if the companion may move.
pub(super) fn start(app: &mut App, gesture: Gesture) {
    if may_move(app) {
        app.pip_life.play.start(gesture, Instant::now());
    }
}

/// The gesture that says it is pleased.
pub(super) fn pleased(app: &mut App) {
    let gesture = match app.settings.pip.who {
        Who::Pip => Gesture::Wag,
        Who::Mishmish => Gesture::SlowBlink,
        Who::Nilo | Who::Pim | Who::Fen | Who::Dot => Gesture::Wave,
    };
    start(app, gesture);
}

/// The toy from the menu.
pub(super) fn toy(app: &mut App) {
    app.pip_ui.napping = false;
    if !may_move(app) {
        return;
    }
    let now = Instant::now();
    app.pip_life.play.asleep = false;
    app.pip_life.play.start(Gesture::Play, now);
    app.pip_life.fx.hearts(2, now + PLAY_HEARTS_AFTER);
}

/// The other companion has just been picked: it comes in and, where no dialog is in front, says hello.
pub(super) fn arrived(app: &mut App) {
    let now = Instant::now();
    start(app, Gesture::Arrive);
    if app.settings.companion && app.home.board.pip_dialog.is_none() {
        app.pip_life.say(Note {
            kind: NoteKind::Cheer,
            title: None,
            lines: vec![app.settings.pip.who.hello().to_string()],
            actions: Vec::new(),
            until: Some(now + CHEER_FOR),
        });
    }
    if may_move(app) {
        burst(app, 3, false);
    }
}

/// Called on every tick with the mood shown: a settling down before sleep, a stretch on waking and, while awake,
/// a gesture now and then.
pub(super) fn tick(app: &mut App, shown: Mood, now: Instant) {
    app.pip_life.play.expire(now);
    let asleep = app.pip_ui.napping || shown == Mood::Sleeping;
    let fell = asleep && !app.pip_life.play.asleep;
    let woke = !asleep && app.pip_life.play.asleep;
    app.pip_life.play.asleep = asleep;
    // The toy and the entrance were asked for, so a waiting session does not cut them short.
    let asked = matches!(
        app.pip_life.play.at(now),
        Some((Gesture::Play | Gesture::Arrive, _))
    );
    if !may_move(app) || (!asked && (in_hand(app) || shown == Mood::Waiting)) {
        app.pip_life.play.stop();
        app.pip_life.play.rest();
        return;
    }
    let who = app.settings.pip.who;
    if fell {
        let gesture = match who {
            Who::Mishmish => Gesture::Knead,
            _ => Gesture::Yawn,
        };
        app.pip_life.play.start(gesture, now);
    } else if woke {
        app.pip_life.play.start(Gesture::Stretch, now);
        app.pip_life.play.rest();
    } else if !asleep {
        let clock = chrono::Local::now();
        let busy = shown == Mood::Working;
        app.pip_life
            .play
            .idle(who, busy, clock.hour(), clock.date_naive(), now);
    }
}
