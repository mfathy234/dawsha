//! Home's pure parts: which session cards sit in which group and in what order, how a recap row reads, how tall the
//! hourly bars are and how often Home reloads. Nothing here reads a file or draws, so it is tested without a window.

use dawsha_status::rules::RuleState;
use std::time::{Duration, Instant};

/// How often Home reloads its data while it is showing.
pub const REFRESH_EVERY: Duration = Duration::from_secs(5);

/// The group a session card sits in, in the order Home shows the groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardState {
    Needs,
    Working,
    Idle,
    Done,
}

impl CardState {
    /// The group's heading, worded as the Dawsha 1 Home words it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Needs => "Needs you",
            Self::Working => "Working",
            Self::Idle => "Idle",
            Self::Done => "Done",
        }
    }
}

/// One agent session on Home: where it is, what it is called and what it is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCard {
    /// The pane's index in the window's pane list.
    pub pane: usize,
    pub title: String,
    /// The agent's name, such as "Claude Code".
    pub agent: &'static str,
    pub state: CardState,
}

/// The state of an agent session: an ended session is done; otherwise the activity read from its screen decides.
pub fn card_state(activity: Option<RuleState>, ended: bool) -> CardState {
    if ended {
        return CardState::Done;
    }
    match activity {
        Some(RuleState::Blocked) => CardState::Needs,
        Some(RuleState::Working) => CardState::Working,
        Some(RuleState::Idle) | None => CardState::Idle,
    }
}

/// The cards of each group, each group in the order its cards were given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardGroups {
    pub needs: Vec<SessionCard>,
    pub working: Vec<SessionCard>,
    pub idle: Vec<SessionCard>,
    pub done: Vec<SessionCard>,
}

impl CardGroups {
    /// The cards of one group.
    pub fn group(&self, state: CardState) -> &[SessionCard] {
        match state {
            CardState::Needs => &self.needs,
            CardState::Working => &self.working,
            CardState::Idle => &self.idle,
            CardState::Done => &self.done,
        }
    }

    /// How many cards there are in all.
    pub fn len(&self) -> usize {
        self.needs.len() + self.working.len() + self.idle.len() + self.done.len()
    }

    /// Whether there are no cards at all.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Sorts cards into their groups; each group keeps the order of the input.
pub fn group_cards(cards: Vec<SessionCard>) -> CardGroups {
    let mut groups = CardGroups::default();
    for card in cards {
        match card.state {
            CardState::Needs => groups.needs.push(card),
            CardState::Working => groups.working.push(card),
            CardState::Idle => groups.idle.push(card),
            CardState::Done => groups.done.push(card),
        }
    }
    groups
}

/// Which entries of a list to show when several may stand for one agent session: each is its session id, when
/// known, and whether it is live. A session keeps one entry, the first live one, or the first when none is.
pub fn one_per_session(entries: &[(Option<&str>, bool)]) -> Vec<bool> {
    let mut kept: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (at, &(id, live)) in entries.iter().enumerate() {
        let Some(id) = id else {
            continue;
        };
        let held = kept.entry(id).or_insert(at);
        if live && !entries[*held].1 {
            *held = at;
        }
    }
    entries
        .iter()
        .enumerate()
        .map(|(at, (id, _))| id.is_none_or(|id| kept.get(id) == Some(&at)))
        .collect()
}

/// A span of active time as "42m" or "2h 05m", the way the Dawsha 1 Home words it.
pub fn span_text(ms: i64) -> String {
    let minutes = (ms.max(0) + 30_000) / 60_000;
    if minutes < 60 {
        format!("{minutes}m")
    } else {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    }
}

/// A recap row's changes as "+12 −3 · 2 files", or "No changes" when the session changed no file.
pub fn changes_text(files: usize, added: u64, removed: u64) -> String {
    if files == 0 {
        return "No changes".to_string();
    }
    let plural = if files == 1 { "" } else { "s" };
    format!("+{added} −{removed} · {files} file{plural}")
}

/// The bar heights for a chart: each value's share of the largest, scaled to `max_px`. Values that are not finite or
/// not positive draw no bar; an all-zero series draws nothing.
pub fn bar_heights(values: &[f64], max_px: f32) -> Vec<f32> {
    let clean: Vec<f64> = values
        .iter()
        .map(|value| {
            if value.is_finite() && *value > 0.0 {
                *value
            } else {
                0.0
            }
        })
        .collect();
    let largest = clean.iter().copied().fold(0.0_f64, f64::max);
    if largest <= 0.0 {
        return vec![0.0; values.len()];
    }
    clean
        .iter()
        .map(|value| (value / largest) as f32 * max_px)
        .collect()
}

/// Decides when Home may reload: the first time it shows, then at most once every [`REFRESH_EVERY`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RefreshGate {
    last: Option<Instant>,
}

impl RefreshGate {
    /// Whether a reload is due at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|at| now.saturating_duration_since(at) >= REFRESH_EVERY)
    }

    /// Records that a reload started at `now`.
    pub fn mark(&mut self, now: Instant) {
        self.last = Some(now);
    }
}
