//! Motion tokens: how long state changes take, how far they travel and how they ease. Everything animated in the
//! design system takes its timing from here, and all of it stops when reduced motion is on.

use iced::animation::{Animation, Easing};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static REDUCED: AtomicBool = AtomicBool::new(false);

/// Turns reduced motion on or off: the person's choice, else the system's "show animations" setting.
pub fn set_reduced(reduced: bool) {
    REDUCED.store(reduced, Ordering::Relaxed);
}

/// Whether reduced motion is on.
pub fn reduced() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

/// Whether Windows asks for less motion ("Show animations in Windows" off). False off Windows or
/// when the setting cannot be read.
pub fn system_reduced_motion() -> bool {
    dawsha_winsafe::reduced_motion()
}

/// Hover fades in and out: quick enough to feel direct, slow enough to feel calm.
pub const HOVER: Duration = Duration::from_millis(100);
/// Press darkens almost at once.
pub const PRESS: Duration = Duration::from_millis(100);
/// A selection indicator sliding to its new item.
pub const SLIDE: Duration = Duration::from_millis(160);
/// A switch's thumb.
pub const TOGGLE: Duration = Duration::from_millis(160);
/// The lit row of a list moving by key.
pub const GLIDE: Duration = Duration::from_millis(90);
/// A menu or popover opening, and how far it comes from the side of the control that opened it.
pub const MENU: Duration = Duration::from_millis(120);
pub const MENU_RISE: f32 = 4.0;
/// A dialog, a notice or a sent message arriving, and how far it rises.
pub const ARRIVE: Duration = Duration::from_millis(150);
pub const ARRIVE_RISE: f32 = 6.0;
/// A notice leaving.
pub const LEAVE: Duration = Duration::from_millis(120);
/// The "Jump to latest" pill arriving.
pub const PILL: Duration = Duration::from_millis(140);
/// A tool card or folded text opening or closing.
pub const FOLD: Duration = Duration::from_millis(150);
/// A session's state changing colour.
pub const STATE: Duration = Duration::from_millis(200);
/// The docked side panel coming in or going out.
pub const PANEL: Duration = Duration::from_millis(180);
/// The mark on a row the agent just touched: it slides in, then its tint fades.
pub const TOUCH_IN: Duration = Duration::from_millis(150);
pub const TOUCH_TINT: Duration = Duration::from_millis(900);
/// The one ring round the dot of what the agent just touched.
pub const PING: Duration = Duration::from_millis(1200);
/// A summary number counting to its new value.
pub const COUNT: Duration = Duration::from_millis(420);
/// How long a read may take before its placeholder shows.
pub const PLACEHOLDER_AFTER: Duration = Duration::from_millis(150);

/// An eased on/off animation lasting `duration`, or instant under reduced motion.
pub fn flag(initial: bool, duration: Duration) -> Animation<bool> {
    let duration = if reduced() { Duration::ZERO } else { duration };
    Animation::new(initial)
        .easing(Easing::EaseOutCubic)
        .duration(duration)
}

/// Where `animation` stands at `now`, from 0 to 1. Reduced motion turned on halfway puts it at its end.
pub fn value(animation: &Animation<bool>, now: Instant) -> f32 {
    if reduced() {
        f32::from(u8::from(animation.value()))
    } else {
        animation.interpolate(0.0, 1.0, now)
    }
}

/// How far a move that began at `since` has come after `duration`, eased out, from 0 to 1.
pub fn eased(since: Instant, duration: Duration) -> f32 {
    if reduced() {
        return 1.0;
    }
    let left = 1.0 - (since.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.0);
    1.0 - left * left * left
}

/// Whether a move that began at `since` is still under way.
pub fn moving(since: Instant, duration: Duration) -> bool {
    !reduced() && since.elapsed() < duration
}
