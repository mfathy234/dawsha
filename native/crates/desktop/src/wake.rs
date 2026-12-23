//! When the window does its work. Every tick rebuilds the whole screen, so a tick runs when
//! something arrived ([`now`]), at the display's rate only while something really moves, and
//! slowly otherwise.

use crate::app::App;
use crate::ui::motion::reduced;
use iced::futures::Stream;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// One frame at 60 per second.
const FRAME: Duration = Duration::from_millis(16);
/// Pip's breathing while an agent works or waits.
const BREATH: Duration = Duration::from_millis(66);
/// One of the companion's short gestures.
const GESTURE: Duration = Duration::from_millis(33);
/// Clocks, timers and checks while the window shows.
const SHOWN: Duration = Duration::from_millis(125);
/// The same once nothing has happened for [`SETTLED`] and no agent works or waits.
const RESTING: Duration = Duration::from_millis(500);
/// How long after the last key, click or answer the window keeps its usual pace.
const SETTLED: Duration = Duration::from_secs(2);
/// The same while the window is hidden.
const HIDDEN: Duration = Duration::from_millis(500);
/// How often arriving output is read while the window is hidden.
const HIDDEN_OUTPUT: Duration = Duration::from_millis(100);

static ARRIVED: Notify = Notify::const_new();

/// Something for the window arrived on another thread: a tick follows within a frame.
pub fn now() {
    ARRIVED.notify_one();
}

/// The shortest time between two ticks that arriving work causes.
pub fn output_gap(app: &App) -> Duration {
    if seen(app) {
        FRAME
    } else {
        HIDDEN_OUTPUT
    }
}

/// How often the window ticks with nothing arriving.
pub fn pace(app: &App) -> Duration {
    if !seen(app) {
        return HIDDEN;
    }
    let replays = app.recording_replay.as_ref().is_some_and(|r| r.playing);
    let life = &app.pip_life;
    let pip = !reduced()
        && (app.companion.lift() > 0.0
            || !life.fx.particles.is_empty()
            || life.walk.is_some_and(|walk| walk.moving(Instant::now())));
    let busy = app.companion.working + app.waiting > 0;
    if replays || pip {
        FRAME
    } else if !reduced() && life.play.running() {
        GESTURE
    } else if app.settings.companion && !reduced() && busy {
        BREATH
    } else if !busy && app.stirred.elapsed() > SETTLED {
        RESTING
    } else {
        SHOWN
    }
}

fn seen(app: &App) -> bool {
    app.window_visible || app.mini_window.is_some()
}

/// Yields once for each batch of arrivals, never closer together than `gap`.
pub fn arrivals(gap: &Duration) -> impl Stream<Item = ()> {
    iced::futures::stream::unfold((*gap, false), |(gap, waited)| async move {
        if waited {
            tokio::time::sleep(gap).await;
        }
        ARRIVED.notified().await;
        Some(((), (gap, true)))
    })
}
