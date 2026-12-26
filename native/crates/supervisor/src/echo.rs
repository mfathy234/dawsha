//! Tells the supervisor at once when a session prints just after a key press, so the echo of that key does not wait
//! for the next tick.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long after a key press what a session prints is passed on at once.
const WINDOW: Duration = Duration::from_millis(60);
/// The shortest time between two early ticks, so a flood of output does not spin the supervisor.
const APART: Duration = Duration::from_millis(4);

#[derive(Default)]
pub(crate) struct Echo {
    times: Mutex<Times>,
    pub(crate) wake: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

#[derive(Default)]
struct Times {
    typed: Option<Instant>,
    woke: Option<Instant>,
}

impl Echo {
    pub(crate) fn typed(&self, now: Instant) {
        self.times().typed = Some(now);
    }

    pub(crate) fn printed(&self, now: Instant) {
        if self.due(now) {
            if let Some(wake) = self.wake.get() {
                wake();
            }
        }
    }

    fn times(&self) -> MutexGuard<'_, Times> {
        self.times.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn due(&self, now: Instant) -> bool {
        let mut times = self.times();
        let recent = |at: Option<Instant>, within| {
            at.is_some_and(|at| now.saturating_duration_since(at) < within)
        };
        let due = recent(times.typed, WINDOW) && !recent(times.woke, APART);
        if due {
            times.woke = Some(now);
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_wakes_only_just_after_typing_and_not_in_a_flood() {
        let echo = Echo::default();
        let start = Instant::now();
        assert!(!echo.due(start));
        echo.typed(start);
        assert!(echo.due(start + Duration::from_millis(5)));
        assert!(!echo.due(start + Duration::from_millis(6)));
        assert!(echo.due(start + Duration::from_millis(12)));
        assert!(!echo.due(start + WINDOW));
    }
}
