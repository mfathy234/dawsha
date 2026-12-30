//! Dawsha: keeps the pointer inside a part of the window while a widget keeps it. Putting it back after each move is not
//! enough: one fast move ends outside the window, and nothing of that reaches the window any more.
use std::sync::atomic::{AtomicBool, Ordering};

static UP: AtomicBool = AtomicBool::new(false);

/// The sides of the fence on the screen: left, top, right, bottom.
pub(crate) type Sides = (i32, i32, i32, i32);

/// Where a part of the window (left, top, right, bottom in the window's own measure) is on the screen.
pub(crate) fn sides(
    window: (i32, i32),
    part: (f32, f32, f32, f32),
    scale: f32,
) -> Sides {
    let near = |at: f32, from: i32| from + (at * scale).ceil() as i32;
    let far = |at: f32, from: i32| from + (at * scale).floor() as i32;
    let (left, top) = (near(part.0, window.0), near(part.1, window.1));
    // Never empty: that would be no fence at all.
    let right = far(part.2, window.0).max(left + 1);
    let bottom = far(part.3, window.1).max(top + 1);
    (left, top, right, bottom)
}

/// Whether the pointer's present limits already keep it inside `asked`. Windows cuts a fence at the edge of the screen,
/// so they need not be the same; and setting one anew sends a move, which would never end.
fn holds(now: Sides, asked: Sides) -> bool {
    now.0 >= asked.0 && now.1 >= asked.1 && now.2 <= asked.2 && now.3 <= asked.3
}

pub(crate) fn put_up(asked: Sides) {
    if UP.load(Ordering::Relaxed)
        && system::limits().is_some_and(|now| holds(now, asked))
    {
        return;
    }
    if system::limit(Some(asked)) {
        UP.store(true, Ordering::Relaxed);
    }
}

/// Takes the fence away, when there is one of ours.
pub(crate) fn take_down() {
    if UP.swap(false, Ordering::Relaxed) {
        let _ = system::limit(None);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod system {
    use super::Sides;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ClipCursor, GetClipCursor,
    };

    pub fn limits() -> Option<Sides> {
        let mut now = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `now` is a valid place for the answer during the call.
        let known = unsafe { GetClipCursor(&raw mut now) } != 0;
        known.then_some((now.left, now.top, now.right, now.bottom))
    }

    pub fn limit(to: Option<Sides>) -> bool {
        let to = to.map(|(left, top, right, bottom)| RECT {
            left,
            top,
            right,
            bottom,
        });
        let place = to.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: `place` is null, which frees the pointer, or points to `to`, which outlives the call.
        unsafe { ClipCursor(place) != 0 }
    }
}

#[cfg(not(windows))]
mod system {
    use super::Sides;

    pub fn limits() -> Option<Sides> {
        None
    }

    pub fn limit(_to: Option<Sides>) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{holds, sides};

    #[test]
    fn the_fence_is_inside_its_part_of_the_window_and_is_set_once() {
        let asked = sides((-100, 50), (10.2, 20.0, 110.9, 90.0), 1.5);
        assert_eq!(asked, (-84, 80, 66, 185));
        // Cut at the edge of the screen it still holds; the whole screen does not.
        assert!(holds((0, 80, 66, 185), asked));
        assert!(!holds((0, 0, 1920, 1080), asked));
        assert_eq!(sides((0, 0), (5.0, 5.0, 5.0, 5.0), 1.0), (5, 5, 6, 6));
    }
}
