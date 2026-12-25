//! When the window does its work. Every message rebuilds the whole screen, so one runs when
//! something arrived ([`now`] and [`printed`]), never more than once per displayed frame, and on a
//! slow clock otherwise. It also remembers the pointer, so moving it costs no message.

use crate::app::App;
use iced::futures::Stream;
use iced::{window, Point};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::{watch, Notify};

/// The shortest time between two reads of what arrives, however fast the window draws.
const APART: Duration = Duration::from_millis(16);
/// The same while the person works in another program: still moving, for half the work.
const APART_AWAY: Duration = Duration::from_millis(50);
/// The longest wait for the window to draw, for when it has stopped drawing.
const NO_FRAME: Duration = Duration::from_millis(100);
/// Clocks, timers and checks while the window shows.
const SHOWN: Duration = Duration::from_millis(125);
/// The same once nothing has happened for [`SETTLED`] and no agent works or waits.
const RESTING: Duration = Duration::from_millis(500);
/// How long after the last key, click, answer or output the window keeps its usual pace.
const SETTLED: Duration = Duration::from_secs(2);
/// The same while the window is hidden.
const HIDDEN: Duration = Duration::from_millis(500);
/// How often arriving work is read while the main window is out of sight.
const HIDDEN_OUTPUT: Duration = Duration::from_millis(100);
const NO_POINTER: u64 = u64::MAX;

static ARRIVED: Notify = Notify::const_new();
static PRINTED: Notify = Notify::const_new();
static FRAMES: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::Sender::new(0));
static POINTER: AtomicU64 = AtomicU64::new(NO_POINTER);
/// Windows on the move and where each has got to.
static MOVING: Mutex<Vec<(window::Id, Point)>> = Mutex::new(Vec::new());
static AWAY: AtomicBool = AtomicBool::new(false);
static DRAGGING: AtomicBool = AtomicBool::new(false);

/// Something for the window arrived on another thread: a tick follows within a frame.
pub fn now() {
    ARRIVED.notify_one();
}

/// The supervisor sent something: its messages are read within a frame.
pub fn printed() {
    PRINTED.notify_one();
}

/// The window drew a frame.
pub fn drawn() {
    FRAMES.send_modify(|frames| *frames = frames.wrapping_add(1));
}

pub fn pointer_moved(at: Point) {
    let bits = u64::from(at.x.to_bits()) << 32 | u64::from(at.y.to_bits());
    POINTER.store(bits, Ordering::Relaxed);
}

/// Where the pointer last was, once [`pointer_moved`] has said.
pub fn pointer() -> Option<Point> {
    let bits = POINTER.load(Ordering::Relaxed);
    (bits != NO_POINTER).then(|| {
        Point::new(
            f32::from_bits((bits >> 32) as u32),
            f32::from_bits(bits as u32),
        )
    })
}

/// A window moved. True for the first move only: the rest are kept for [`moved_to`], since a message for each would
/// redraw every window hundreds of times during one drag.
pub fn window_moved(id: window::Id, to: Point) -> bool {
    let Ok(mut moving) = MOVING.lock() else {
        return true;
    };
    if let Some((_, at)) = moving.iter_mut().find(|(moved, _)| *moved == id) {
        *at = to;
        return false;
    }
    moving.push((id, to));
    true
}

/// Where the window has got to since its first move; its next move counts as a first one again.
pub fn moved_to(id: window::Id) -> Option<Point> {
    let mut moving = MOVING.lock().ok()?;
    let place = moving.iter().position(|(moved, _)| *moved == id)?;
    Some(moving.swap_remove(place).1)
}

/// Whether pointer moves are sent as messages: only while something is being dragged.
pub fn set_dragging(on: bool) {
    DRAGGING.store(on, Ordering::Relaxed);
}

/// Whether another program has the keyboard.
pub fn set_away(on: bool) {
    AWAY.store(on, Ordering::Relaxed);
}

pub fn dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

/// How often the window ticks with nothing arriving.
pub fn pace(app: &App) -> Duration {
    if !seen(app) {
        return HIDDEN;
    }
    let busy = app.companion.working + app.waiting > 0;
    if !busy && app.stirred.elapsed() > SETTLED {
        RESTING
    } else {
        SHOWN
    }
}

/// Whether any window of Dawsha shows.
pub fn seen(app: &App) -> bool {
    app.main_on_screen() || app.mini_window.is_some()
}

/// Whether what agents print is read once per frame. Mini alone repaints ten times a second at most, so with the main
/// window out of sight a faster read would only rebuild a screen nobody sees.
pub fn reads_every_frame(app: &App) -> bool {
    app.main_on_screen()
}

/// Yields once for each batch of [`now`] arrivals, one per frame while the window is `shown`.
pub fn arrivals(shown: &bool) -> impl Stream<Item = ()> {
    paced(&ARRIVED, *shown)
}

/// The same for [`printed`].
pub fn output(shown: &bool) -> impl Stream<Item = ()> {
    paced(&PRINTED, *shown)
}

fn paced(arrived: &'static Notify, shown: bool) -> impl Stream<Item = ()> {
    iced::futures::stream::unfold(
        None,
        move |frames: Option<watch::Receiver<u64>>| async move {
            if let Some(mut frames) = frames {
                if shown {
                    let apart = tokio::time::sleep(if AWAY.load(Ordering::Relaxed) {
                        APART_AWAY
                    } else {
                        APART
                    });
                    let _ = tokio::time::timeout(NO_FRAME, frames.changed()).await;
                    apart.await;
                } else {
                    tokio::time::sleep(HIDDEN_OUTPUT).await;
                }
            }
            arrived.notified().await;
            Some(((), Some(FRAMES.subscribe())))
        },
    )
}
