//! Motion tokens: how long state changes take and how they ease. Everything animated in the
//! design system takes its timing from here, and all of it stops when reduced motion is on.

use iced::animation::{Animation, Easing};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static REDUCED: AtomicBool = AtomicBool::new(false);

/// Turns reduced motion on or off (the system's "show animations" setting).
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
/// Selection moves (view pill, segment, tab underline) and toggles.
pub const MOVE: Duration = Duration::from_millis(200);
/// A selection indicator sliding to its new item.
pub const SLIDE: Duration = Duration::from_millis(160);
/// A menu or popover opening.
pub const POP: Duration = Duration::from_millis(160);
/// A dialog or toast arriving.
pub const ARRIVE: Duration = Duration::from_millis(200);
/// Overlays appear (menus, popovers, dialogs, toasts).
pub const ENTER: Duration = Duration::from_millis(180);
/// Overlays leave, faster than they came.
pub const EXIT: Duration = Duration::from_millis(120);

/// An eased on/off animation lasting `duration`, or instant under reduced motion.
pub fn flag(initial: bool, duration: Duration) -> Animation<bool> {
    let duration = if reduced() { Duration::ZERO } else { duration };
    Animation::new(initial)
        .easing(Easing::EaseOutCubic)
        .duration(duration)
}
