//! Pip's state, kept up to date from the panes on every tick, and its counters for today.

use super::prefs::change_settings;
use super::{pip_life, pip_play, App};
use crate::companion::{animates, Mood};
use crate::mini::{pill_for, Pill};
use crate::pip_stats::Stat;
use std::time::Instant;

/// Reads the panes' status into Pip and moves its animation on, at most one frame per tick. Every session
/// finishing its work is one cheer, and dozing off is one nap.
pub(super) fn companion_tick(app: &mut App) {
    let now = Instant::now();
    let pills: Vec<Pill> = app.panes.iter().map(pill_for).collect();
    let needs = pills.iter().filter(|p| **p == Pill::NeedsYou).count();
    let working = pills.iter().filter(|p| **p == Pill::Working).count();
    let was_working = app.companion.working > 0;
    let slept = app.companion.asleep;
    app.companion.observe(needs, working, now);
    let shown = app.settings.pip.mood(
        app.companion.mood(now),
        crate::companion_prefs::minute_of_day(),
    );
    let on_screen = app.window_visible || app.mini_window.is_some();
    let animate = on_screen && animates(app.reduced_motion) && app.companion.moving(shown);
    app.companion.advance(now, animate);
    app.companion.asleep = shown == Mood::Sleeping;
    pip_life::tick(app, &pills, now);
    pip_play::tick(app, shown, now);
    if !app.settings.companion {
        return;
    }
    if was_working && working == 0 && needs == 0 {
        if !app
            .settings
            .pip
            .quiet_at(crate::companion_prefs::minute_of_day())
        {
            pip_life::burst(app, 3, true);
        }
        count(app, Stat::Cheer);
    }
    if app.companion.asleep && !slept {
        count(app, Stat::Nap);
    }
}

/// Pip was petted.
pub(super) fn pet_counted(app: &mut App) {
    pip_life::burst(app, 3, false);
    count(app, Stat::Pet);
}

pub(super) fn count(app: &mut App, stat: Stat) {
    let today = chrono::Local::now().date_naive();
    change_settings(app, |settings| {
        settings.pip_stats = settings.pip_stats.bumped(stat, today);
    });
}
