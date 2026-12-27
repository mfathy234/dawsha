//! Whether the PC is kept from sleeping: while agents work, plugged in.

use dawsha_winsafe::PowerSource;
use std::time::{Duration, Instant};

/// A gap between two working states this short does not let go.
const GAP: Duration = Duration::from_secs(30);
const CHECK_EVERY: Duration = Duration::from_secs(3);
/// How long commands left in the background count after an agent last worked: a forgotten server must not keep the PC
/// on all night.
const BACKGROUND: Duration = Duration::from_secs(2 * 60 * 60);
/// What Claude Code writes on its last line beside the count of commands and helpers it left running.
const LEFT_RUNNING: &str = "↓ to manage";

/// Whether the foot of an agent's screen says it left something running in the background.
pub fn left_running(tail: &str) -> bool {
    tail.lines()
        .rev()
        .take(3)
        .any(|line| line.contains(LEFT_RUNNING))
}

#[derive(Default)]
pub struct Awake {
    /// None until the app starts for real, so nothing else touches the PC's power.
    pub power: Option<Box<dyn PowerSource>>,
    held: bool,
    busy_at: Option<Instant>,
    worked_at: Option<Instant>,
    checked_at: Option<Instant>,
}

impl std::fmt::Debug for Awake {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Awake").field("held", &self.held).finish()
    }
}

impl Awake {
    /// `busy` is an agent working, or one that will carry on soon. `background` tells whether an agent left something
    /// running; it is asked only when it matters.
    pub fn tick(&mut self, on: bool, busy: bool, background: impl FnOnce() -> bool, now: Instant) {
        if busy {
            self.busy_at = Some(now);
            self.worked_at = Some(now);
        }
        if !on {
            self.busy_at = None;
        }
        let early = self
            .checked_at
            .is_some_and(|at| now.duration_since(at) < CHECK_EVERY);
        if early && (on || !self.held) {
            return;
        }
        self.checked_at = Some(now);
        let lately = self
            .worked_at
            .is_some_and(|at| now.duration_since(at) < BACKGROUND);
        if on && !busy && lately && background() {
            self.busy_at = Some(now);
        }
        let Some(power) = self.power.as_mut() else {
            return;
        };
        let recent = self.busy_at.is_some_and(|at| now.duration_since(at) < GAP);
        let want = recent && power.on_mains();
        if want != self.held && power.hold(want) {
            self.held = want;
        }
    }
}
