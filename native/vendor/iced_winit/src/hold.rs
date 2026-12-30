//! Dawsha: while a widget holds the pointer it stays where it was and only how far it was moved is counted, so that a
//! look around never ends at the edge of the screen. Only for a window that has the keyboard.
use crate::fence;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use winit::dpi::PhysicalPosition;

static HELD: AtomicBool = AtomicBool::new(false);
/// The place a widget keeps the pointer at, buttons or not, in the window's own measure.
#[derive(Debug, Clone, Copy)]
pub struct Keep {
    /// Where the pointer goes back to after each move.
    pub at: (f32, f32),
    /// What it can never leave, however fast it is moved: left, top, right, bottom.
    pub inside: (f32, f32, f32, f32),
}

static KEPT: Mutex<Option<Keep>> = Mutex::new(None);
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

/// Keeps the pointer until this is asked with None.
pub fn keep_pointer(at: Option<Keep>) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.is_some() != at.is_some() {
        let mut path = PATH.lock().unwrap_or_else(PoisonError::into_inner);
        *path = Path {
            from: None,
            moved: (0.0, 0.0),
        };
    }
    *kept = at;
    if at.is_none() {
        fence::take_down();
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

fn put_up(window: &winit::window::Window, kept: Option<Keep>, scale: f32) {
    if let (Some(kept), Ok(at)) = (kept, window.inner_position()) {
        fence::put_up(fence::sides((at.x, at.y), kept.inside, scale));
    }
}

/// Lets the pointer go anywhere when the window loses the keyboard.
pub(crate) fn left() {
    PATH.lock().unwrap_or_else(PoisonError::into_inner).from = None;
    fence::take_down();
}

/// Counts a move and puts the pointer back.
pub(crate) fn moved(
    window: &winit::window::Window,
    to: PhysicalPosition<f64>,
    scale: f32,
) {
    let kept = *KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.is_none() && !HELD.load(Ordering::Relaxed) {
        return;
    }
    let mut path = PATH.lock().unwrap_or_else(PoisonError::into_inner);
    if !window.has_focus() {
        path.from = None;
        fence::take_down();
        return;
    }
    if let (None, Some(Keep { at: (x, y), .. })) = (path.from, kept) {
        // The way to its place is no look around.
        let place = PhysicalPosition::new(
            f64::from(x * scale).round(),
            f64::from(y * scale).round(),
        );
        if window.set_cursor_position(place).is_ok() {
            path.from = Some(place);
            put_up(window, kept, scale);
            return;
        }
    }
    put_up(window, kept, scale);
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
