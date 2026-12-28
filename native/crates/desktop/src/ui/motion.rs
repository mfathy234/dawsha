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
/// A switch's thumb.
pub const TOGGLE: Duration = Duration::from_millis(300);
/// The lit row of a list moving by key.
pub const GLIDE: Duration = Duration::from_millis(90);
/// A menu or popover opening, and how far it comes from the side of the control that opened it.
pub const MENU: Duration = Duration::from_millis(280);
pub const MENU_RISE: f32 = 8.0;
/// A dialog, a notice or a sent message arriving, and how far it rises.
pub const ARRIVE: Duration = Duration::from_millis(400);
pub const ARRIVE_RISE: f32 = 10.0;
/// A notice leaving.
pub const LEAVE: Duration = Duration::from_millis(100);
/// The "Jump to latest" pill arriving.
pub const PILL: Duration = Duration::from_millis(320);
/// A tool card or folded text opening or closing.
pub const FOLD: Duration = Duration::from_millis(300);
/// A session's state changing colour.
pub const STATE: Duration = Duration::from_millis(200);
/// The docked side panel coming in or going out.
pub const PANEL: Duration = Duration::from_millis(340);
/// The mark on a row the agent just touched: it slides in, then its tint fades.
pub const TOUCH_IN: Duration = Duration::from_millis(150);
pub const TOUCH_TINT: Duration = Duration::from_millis(900);
/// The one ring round the dot of what the agent just touched.
pub const PING: Duration = Duration::from_millis(1200);
/// A summary number counting to its new value.
pub const COUNT: Duration = Duration::from_millis(420);
/// A bar growing to a new value.
pub const GROW: Duration = Duration::from_millis(420);
/// How long a read may take before its placeholder shows.
pub const PLACEHOLDER_AFTER: Duration = Duration::from_millis(150);

/// An eased on/off animation lasting `duration`, or instant under reduced motion.
pub fn flag(initial: bool, duration: Duration) -> Animation<bool> {
    let duration = if reduced() { Duration::ZERO } else { duration };
    Animation::new(initial)
        .easing(Easing::EaseOutCubic)
        .duration(duration)
}

/// The app's one spring as (share of the time, share of the way): quick away, about 6% past the end, at rest by
/// the end.
const SPRING: [(f32, f32); 13] = [
    (0.0, 0.0),
    (0.0105, 0.009),
    (0.021, 0.035),
    (0.044, 0.141),
    (0.129, 0.723),
    (0.167, 0.938),
    (0.194, 1.017),
    (0.225, 1.055),
    (0.254, 1.064),
    (0.295, 1.052),
    (0.403, 1.009),
    (0.5, 0.997),
    (1.0, 1.0),
];

/// How far past its end a sprung move may be drawn, in pixels, however long the way was.
const MOST_PAST: f32 = 6.0;

/// Where the spring stands `t` of the way through its time, for what moves or grows.
pub fn spring_curve(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    SPRING
        .windows(2)
        .find(|pair| t <= pair[1].0)
        .map_or(1.0, |pair| {
            let ((from, low), (to, high)) = (pair[0], pair[1]);
            low + (high - low) * (t - from) / (to - from)
        })
}

/// [`flag`] on the spring. What ends in a colour or an alpha clamps the value.
pub fn spring(initial: bool, duration: Duration) -> Animation<bool> {
    flag(initial, duration).easing(Easing::Custom(spring_curve))
}

/// The way from `from` to `to` at the spring's `t`, never drawn further past the end than a few pixels.
pub fn between(from: f32, to: f32, t: f32) -> f32 {
    let way = to - from;
    if t <= 1.0 {
        from + way * t
    } else {
        to + (way * (t - 1.0)).clamp(-MOST_PAST, MOST_PAST)
    }
}

/// The time a spring takes for a way of `distance` pixels: a short one for a short way.
pub fn travel(distance: f32) -> Duration {
    Duration::from_millis((260.0 + distance.abs() * 0.65).min(520.0) as u64)
}

fn share(since: Instant, duration: Duration) -> f32 {
    (since.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.0)
}

/// How far a sprung move that began at `since` has come; a little past 1 on the way.
pub fn sprung(since: Instant, duration: Duration) -> f32 {
    if reduced() {
        return 1.0;
    }
    spring_curve(share(since, duration))
}

/// The spring without its bounce, for a size that would push its neighbours about or a panel that would leave
/// a gap behind it.
pub fn settled(since: Instant, duration: Duration) -> f32 {
    if reduced() {
        return 1.0;
    }
    1.0 - (1.0 - share(since, duration)).powi(4)
}

/// Where `animation` stands at `now`, from 0 to 1. Reduced motion turned on halfway puts it at its end.
pub fn value(animation: &Animation<bool>, now: Instant) -> f32 {
    if reduced() {
        f32::from(u8::from(animation.value()))
    } else {
        animation.interpolate(0.0, 1.0, now)
    }
}

/// How far a change that began at `since` has come after `duration`, eased out, from 0 to 1: for counters, tints
/// and what is leaving.
pub fn eased(since: Instant, duration: Duration) -> f32 {
    if reduced() {
        return 1.0;
    }
    let left = 1.0 - share(since, duration);
    1.0 - left * left * left
}

/// Whether a move that began at `since` is still under way.
pub fn moving(since: Instant, duration: Duration) -> bool {
    !reduced() && since.elapsed() < duration
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spring_starts_at_rest_ends_in_place_and_hardly_overshoots() {
        assert_eq!(spring_curve(0.0), 0.0);
        assert_eq!(spring_curve(1.0), 1.0);
        let most = (0..=1000_u16)
            .map(|step| spring_curve(f32::from(step) / 1000.0))
            .fold(0.0_f32, f32::max);
        assert!(most > 1.0 && most < 1.08, "{most}");
        assert_eq!(between(0.0, 500.0, 1.06), 506.0);
    }
}
