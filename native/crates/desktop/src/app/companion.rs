//! Pip's state, kept up to date from the panes on every tick.

use super::App;
use crate::companion::animates;
use crate::mini::{pill_for, Pill};
use std::time::Instant;

/// Reads the panes' status into Pip and moves its animation on, at most one frame per tick.
pub(super) fn companion_tick(app: &mut App) {
    let now = Instant::now();
    let pills: Vec<Pill> = app.panes.iter().map(pill_for).collect();
    let needs = pills.iter().filter(|p| **p == Pill::NeedsYou).count();
    let working = pills.iter().filter(|p| **p == Pill::Working).count();
    app.companion.observe(needs, working, now);
    app.companion.advance(now, animates(app.reduced_motion));
}
