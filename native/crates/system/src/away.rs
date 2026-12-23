//! Away detection and catch-up rows shared by the desktop window.

/// The minimum absence that can produce a catch-up card.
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

/// A session snapshot used to decide what belongs in catch-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatchUpSession {
    /// Stable pane ID.
    pub pane_id: String,
    /// Session name.
    pub name: String,
    /// Current state.
    pub state: CatchUpState,
    /// Whether the session has unread output.
    pub unread: bool,
    /// When it began waiting or became idle.
    pub since: u64,
    /// One line describing what it waits for or completed.
    pub line: String,
    /// Whether it worked during this absence.
    pub worked: bool,
    /// Failed check summary, empty when checks pass.
    pub ci_failed: String,
    /// Changed file count if known.
    pub changed: Option<u64>,
}

/// Session states used in catch-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatchUpState {
    /// Waiting for the owner.
    Needs,
    /// Still working.
    Working,
    /// A turn finished.
    Done,
    /// Quiet but still open.
    Idle,
    /// Process exited.
    Exited,
}

/// The type of catch-up row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatchUpKind {
    /// Needs a response.
    Needs,
    /// Finished with unread output.
    Done,
    /// Has a failing check.
    Ci,
}

/// One row shown in the catch-up card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatchUpRow {
    /// Stable pane ID.
    pub pane_id: String,
    /// Row category.
    pub kind: CatchUpKind,
    /// Short state label.
    pub label: String,
    /// Session name.
    pub name: String,
    /// One line of detail.
    pub what: String,
}

fn wait(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes == 0 {
        String::new()
    } else if minutes < 60 {
        format!(" · {minutes}m")
    } else {
        format!(" · {}h", minutes / 60)
    }
}

/// Builds rows for waiting sessions, unread completions and failing checks in Dawsha 1's order.
pub fn catch_up_rows(sessions: &[CatchUpSession], now: u64) -> Vec<CatchUpRow> {
    let mut sessions = sessions.to_vec();
    sessions.sort_by_key(|session| session.since);
    let mut rows = Vec::new();
    for session in sessions {
        if session.state == CatchUpState::Needs {
            rows.push(CatchUpRow {
                pane_id: session.pane_id,
                kind: CatchUpKind::Needs,
                label: format!("Needs you{}", wait(now.saturating_sub(session.since))),
                name: session.name,
                what: session.line,
            });
        } else if !session.ci_failed.is_empty() {
            rows.push(CatchUpRow {
                pane_id: session.pane_id,
                kind: CatchUpKind::Ci,
                label: "CI failed".into(),
                name: session.name,
                what: session.ci_failed,
            });
        } else if session.unread && matches!(session.state, CatchUpState::Done | CatchUpState::Idle)
        {
            rows.push(CatchUpRow {
                pane_id: session.pane_id,
                kind: CatchUpKind::Done,
                label: "Done".into(),
                name: session.name,
                what: session.line,
            });
        }
    }
    rows.sort_by_key(|row| match row.kind {
        CatchUpKind::Needs => 0,
        CatchUpKind::Done => 1,
        CatchUpKind::Ci => 2,
    });
    rows
}

/// Formats the time away, number of sessions that worked and an optional limit change.
pub fn catch_up_headline(away_ms: u64, worked: usize, limit: &str) -> String {
    let minutes = away_ms / 60_000;
    let time = if minutes < 60 {
        format!("{minutes}m")
    } else if minutes.is_multiple_of(60) {
        format!("{}h", minutes / 60)
    } else {
        format!("{}h {}m", minutes / 60, minutes % 60)
    };
    let sessions = match worked {
        0 => String::new(),
        1 => "1 session worked".into(),
        count => format!("{count} sessions worked"),
    };
    [time, sessions, limit.to_string()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Describes a changed 5-hour limit percentage, or an empty string when a reading is missing or unchanged.
pub fn limit_sentence(before: Option<f64>, after: Option<f64>) -> String {
    let (Some(before), Some(after)) = (before, after) else {
        return String::new();
    };
    if !before.is_finite() || !after.is_finite() || before.round() == after.round() {
        return String::new();
    }
    format!(
        "5h limit went from {:.0}% to {:.0}%",
        before.round(),
        after.round()
    )
}

/// Whether settings and elapsed time warrant showing a non-empty catch-up card.
pub fn catch_up_wanted(away_ms: u64, enabled: bool, rows: &[CatchUpRow]) -> bool {
    enabled && away_ms >= AWAY_MIN_MS && !rows.is_empty()
}
