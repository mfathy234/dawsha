//! Away detection for the desktop window.

/// The minimum absence that can produce the card of what happened.
pub const AWAY_MIN_MS: u64 = 20 * 60_000;
/// Idle time after which the owner counts as away while the window is focused.
pub const IDLE_AWAY_SECONDS: u64 = 300;

/// Facts used to decide whether the owner is away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwayFacts {
    /// Whether Dawsha has focus.
    pub window_focused: bool,
    /// Whether the user session is locked.
    pub locked: bool,
    /// Whether the computer is suspended.
    pub suspended: bool,
    /// Seconds since the last input.
    pub idle_seconds: u64,
}

/// The remembered start of an absence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AwayMemory {
    /// Epoch milliseconds, or None while present.
    pub since: Option<u64>,
}

/// A change in away state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwayChange {
    /// True when the owner just left.
    pub away: bool,
    /// When the owner left, or the remembered start on return.
    pub since: u64,
}

/// The new away memory and an optional change since the previous observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwayStep {
    /// Updated memory.
    pub memory: AwayMemory,
    /// The transition, if one happened.
    pub change: Option<AwayChange>,
}

/// Whether the facts say the owner is away.
pub fn is_away(facts: AwayFacts) -> bool {
    !facts.window_focused
        || facts.locked
        || facts.suspended
        || facts.idle_seconds >= IDLE_AWAY_SECONDS
}

/// Updates away memory once and dates idle-based absence from the start of idleness.
pub fn step_away(memory: AwayMemory, facts: AwayFacts, now: u64) -> AwayStep {
    let away = is_away(facts);
    if away && memory.since.is_none() {
        let idle_since = if facts.window_focused && !facts.locked && !facts.suspended {
            now.saturating_sub(facts.idle_seconds.saturating_mul(1000))
        } else {
            now
        };
        return AwayStep {
            memory: AwayMemory {
                since: Some(idle_since),
            },
            change: Some(AwayChange {
                away: true,
                since: idle_since,
            }),
        };
    }
    if !away {
        if let Some(since) = memory.since {
            return AwayStep {
                memory: AwayMemory { since: None },
                change: Some(AwayChange { away: false, since }),
            };
        }
    }
    AwayStep {
        memory,
        change: None,
    }
}
