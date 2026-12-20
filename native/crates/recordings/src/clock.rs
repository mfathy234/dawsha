//! The two clocks the recorder reads: elapsed time for event offsets, and wall time for ids and sidecars.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The two clocks the recorder reads: elapsed time for event offsets, wall time for ids and sidecars.
pub trait Clock: Send + Sync {
    /// Milliseconds on a clock that never goes backwards.
    fn monotonic_ms(&self) -> i64;
    /// Milliseconds since the Unix epoch.
    fn wall_ms(&self) -> i64;
}

/// The real clocks.
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    /// A clock whose monotonic time starts at zero now.
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn monotonic_ms(&self) -> i64 {
        i64::try_from(self.origin.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    fn wall_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(0)
    }
}
