//! Poll timing for background watchers: a slower cadence while the window is hidden, and a loop that never overlaps its own runs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// The slowest poll while the window is hidden, in milliseconds.
pub const HIDDEN_POLL_MS: u64 = 8000;
const STOP_CHECK: Duration = Duration::from_millis(50);

/// The delay before the next poll: the base delay while visible, never faster than the hidden cadence otherwise.
pub fn next_delay(base_ms: u64, window_visible: bool) -> u64 {
    if window_visible {
        base_ms
    } else {
        base_ms.max(HIDDEN_POLL_MS)
    }
}

/// A running poll loop; dropping it stops the loop after its current run.
#[derive(Debug)]
pub struct PollLoop {
    stop: Arc<AtomicBool>,
}

impl Drop for PollLoop {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Runs `run` again after each delay, waiting for the previous run to finish first. A run that fails is reported through `log`
/// and the loop goes on. `run_first` runs once right away instead of after the first delay.
pub fn start_poll_loop<R, V>(
    mut run: R,
    base_ms: u64,
    visible: V,
    log: Arc<dyn Fn(&str) + Send + Sync>,
    run_first: bool,
) -> PollLoop
where
    R: FnMut() -> Result<(), String> + Send + 'static,
    V: Fn() -> bool + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let report = Arc::clone(&log);
    let spawned = thread::Builder::new()
        .name("files-poll".into())
        .spawn(move || {
            if !run_first && !sleep_unless_stopped(next_delay(base_ms, visible()), &flag) {
                return;
            }
            while !flag.load(Ordering::SeqCst) {
                if let Err(message) = run() {
                    report(&format!("Watcher poll failed: {message}"));
                }
                if !sleep_unless_stopped(next_delay(base_ms, visible()), &flag) {
                    return;
                }
            }
        });
    if let Err(error) = spawned {
        log(&format!("Could not start the watcher poll: {error}"));
    }
    PollLoop { stop }
}

fn sleep_unless_stopped(total_ms: u64, stop: &AtomicBool) -> bool {
    let mut remaining = Duration::from_millis(total_ms);
    while !remaining.is_zero() {
        if stop.load(Ordering::SeqCst) {
            return false;
        }
        let step = remaining.min(STOP_CHECK);
        thread::sleep(step);
        remaining -= step;
    }
    !stop.load(Ordering::SeqCst)
}
