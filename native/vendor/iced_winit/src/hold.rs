//! Dawsha: while a widget holds the pointer it stays where it was and only how far it was moved is counted, so that a
//! look around never ends at the edge of the screen. Only for a window that has the keyboard.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use winit::dpi::PhysicalPosition;

static HELD: AtomicBool = AtomicBool::new(false);
static PATH: Mutex<Path> = Mutex::new(Path {
    from: None,
    moved: (0.0, 0.0),
});

struct Path {
    from: Option<PhysicalPosition<f64>>,
    moved: (f64, f64),
}

/// Holds the pointer from its next move on, or lets it go.
pub fn hold_pointer(on: bool) {
    if HELD.swap(on, Ordering::Relaxed) != on {
        let mut path = PATH.lock().unwrap_or_else(PoisonError::into_inner);
        *path = Path {
            from: None,
            moved: (0.0, 0.0),
        };
    }
}

/// Whether a widget holds the pointer. It ends when the button comes up, also when that never reaches the widget.
pub fn pointer_held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// How far the held pointer was moved since this was last asked, in pixels of the screen. None when the pointer is
/// free, also because the window has not the keyboard.
pub fn pointer_moved() -> Option<(f32, f32)> {
    let mut path = PATH.lock().unwrap_or_else(PoisonError::into_inner);
    if path.from.is_none() {
        return None;
    }
    let (x, y) = std::mem::take(&mut path.moved);
    Some((x as f32, y as f32))
}

/// Counts a move and puts the pointer back.
pub(crate) fn moved(
    window: &winit::window::Window,
    to: PhysicalPosition<f64>,
) {
    if !HELD.load(Ordering::Relaxed) {
        return;
    }
    let mut path = PATH.lock().unwrap_or_else(PoisonError::into_inner);
    if !window.has_focus() {
        path.from = None;
        return;
    }
    let from = *path.from.get_or_insert(to);
    let by = (to.x - from.x, to.y - from.y);
    // Putting it back is a move of its own, of nothing.
    if by.0.abs() + by.1.abs() < 0.5 {
        return;
    }
    path.moved.0 += by.0;
    path.moved.1 += by.1;
    if window.set_cursor_position(from).is_err() {
        path.from = Some(to);
    }
}
