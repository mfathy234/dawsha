//! The focus timers: Home's 25-minute blocks with breaks, and the one Pip counts down. Both keep time from
//! clock readings, so they stay right while their page is not shown. Pure.

pub const FOCUS_MS: i64 = 25 * 60_000;
pub const BREAK_MS: i64 = 5 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusTimer {
    pub on_break: bool,
    /// When the running block ends; None while it is stopped.
    pub ends_at: Option<i64>,
    /// What was left when it stopped.
    pub left: i64,
    /// Focus blocks finished since the app started.
    pub done: u32,
}

impl Default for FocusTimer {
    fn default() -> Self {
        Self {
            on_break: false,
            ends_at: None,
            left: FOCUS_MS,
            done: 0,
        }
    }
}

impl FocusTimer {
    pub fn length(self) -> i64 {
        if self.on_break {
            BREAK_MS
        } else {
            FOCUS_MS
        }
    }

    pub fn remaining(self, now: i64) -> i64 {
        self.ends_at
            .map_or(self.left, |end| end.saturating_sub(now).max(0))
    }

    pub fn start_or_pause(self, now: i64) -> Self {
        match self.ends_at {
            None => Self {
                ends_at: Some(now.saturating_add(self.left)),
                ..self
            },
            Some(_) => Self {
                left: self.remaining(now),
                ends_at: None,
                ..self
            },
        }
    }

    pub fn reset(self, on_break: bool) -> Self {
        let next = Self { on_break, ..self };
        Self {
            ends_at: None,
            left: next.length(),
            ..next
        }
    }

    /// The timer after a block that ran out, with what to say about it.
    pub fn finished(self, now: i64) -> Option<(Self, &'static str)> {
        if self.ends_at.is_none_or(|end| end > now) {
            return None;
        }
        if self.on_break {
            Some((
                self.reset(false),
                "Break over. Ready for the next focus block?",
            ))
        } else {
            let next = Self {
                done: self.done + 1,
                ..self
            };
            Some((next.reset(true), "Focus block done. Take a 5-minute break."))
        }
    }
}

/// "24:59".
pub fn clock(left_ms: i64) -> String {
    let seconds = (left_ms.max(0) + 999) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
