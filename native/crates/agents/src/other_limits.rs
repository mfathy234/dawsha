//! The limits Dawsha reads from Codex and Antigravity without a running session, each held for a short time so that polling
//! never reads the rollout files or runs `agy usage` again before the hold ends.

use crate::agy_limits::read_agy_limits;
use crate::codex_limits::read_codex_limits;
use dawsha_accounts::LimitEntry;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long Codex's reading is held, as the Electron app holds it.
pub const CODEX_HOLD: Duration = Duration::from_secs(5);
/// How long Antigravity's reading is held, as the Electron app holds it.
pub const AGY_HOLD: Duration = Duration::from_secs(60);

/// One reading and when it was taken; a reading that found nothing is held too.
#[derive(Debug)]
pub struct CachedReading {
    hold: Duration,
    held: Option<(Instant, Option<LimitEntry>)>,
}

impl CachedReading {
    /// A reading that is held for `hold` before it is taken again.
    pub fn new(hold: Duration) -> Self {
        Self { hold, held: None }
    }

    /// The held reading while it is fresh; otherwise `read` is called and its result is held.
    pub fn get_or_read(&mut self, read: impl FnOnce() -> Option<LimitEntry>) -> Option<LimitEntry> {
        if let Some((taken, value)) = &self.held {
            if taken.elapsed() < self.hold {
                return value.clone();
            }
        }
        let value = read();
        self.held = Some((Instant::now(), value.clone()));
        value
    }
}

/// Codex's and Antigravity's limit readings; Claude's come from the saved accounts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnownLimits {
    pub codex: Option<LimitEntry>,
    pub agy: Option<LimitEntry>,
}

/// The two held readers. Keep one for the life of the window and call `read` from a background thread.
#[derive(Debug)]
pub struct OtherLimits {
    codex: CachedReading,
    agy: CachedReading,
}

impl Default for OtherLimits {
    fn default() -> Self {
        Self::new()
    }
}

impl OtherLimits {
    /// Readers with the Electron app's hold times.
    pub fn new() -> Self {
        Self {
            codex: CachedReading::new(CODEX_HOLD),
            agy: CachedReading::new(AGY_HOLD),
        }
    }

    /// The readings as they stand: Codex from `codex_home` (its `sessions` folder), Antigravity from `agy_program` run through
    /// `run`. `now` is Unix milliseconds and dates an Antigravity reading. A missing home or program gives no reading for it.
    pub fn read(
        &mut self,
        codex_home: Option<&Path>,
        agy_program: Option<&Path>,
        now: i64,
        run: impl Fn(&Path) -> Option<String>,
    ) -> KnownLimits {
        KnownLimits {
            codex: self
                .codex
                .get_or_read(|| codex_home.and_then(read_codex_limits)),
            agy: self
                .agy
                .get_or_read(|| read_agy_limits(agy_program, &run, now)),
        }
    }
}
