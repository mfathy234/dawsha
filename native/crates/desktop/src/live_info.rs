//! What the status line and Git say about each agent pane: the model and context for the pane footer and the Session tab.

use crate::app::PaneGitStatus;
use crate::pane::Pane;
use dawsha_core::ids::SessionId;
use dawsha_status::{CachedStatus, StatusInfo};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

/// The status line readings and which panes have a footer.
#[derive(Default)]
pub struct LiveInfo {
    /// The newest reading per agent session id.
    pub statuses: HashMap<String, StatusInfo>,
    /// Codex rollouts already read.
    pub codex_cache: crate::codex_status::CodexCache,
    /// Parsed status files, so an unchanged one is not read again.
    pub cache: HashMap<PathBuf, CachedStatus>,
    /// True while the status folder is being read.
    pub reading: bool,
    /// When the folder was last read.
    pub read_at: Option<Instant>,
    /// The panes whose footer is showing, which have one row less for their terminal.
    pub footers: HashSet<SessionId>,
    /// The sessions already told their context is nearly full; one leaves when it drops again.
    pub context_told: HashSet<SessionId>,
    /// The memory of each on-screen session's processes, in bytes.
    pub memory: HashMap<SessionId, f64>,
    /// When the processes were last read.
    pub memory_at: Option<Instant>,
    /// True while the processes are being read.
    pub memory_reading: bool,
}

/// The branch chip of a footer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// The branch name.
    pub name: String,
    /// "↑2 ↓1", or empty when level with the remote.
    pub sync: String,
}

/// Everything one pane's footer says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Foot {
    /// The model's name, from the status line.
    pub model: Option<String>,
    /// The share of the context window in use.
    pub context: Option<f64>,
    /// How long the session has run.
    pub elapsed: Option<String>,
    /// The memory of the session's processes, "240 MB".
    pub memory: Option<String>,
    /// The session's cost, "$1.20".
    pub cost: Option<String>,
    /// Files changed, lines added and lines removed in the pane's repository.
    pub changes: Option<(usize, u64, u64)>,
    /// How long ago the status line last reported.
    pub age: Option<String>,
    /// Steps done and steps in all of the agent's plan.
    pub plan: Option<(usize, usize)>,
    /// The repository's branch.
    pub branch: Option<Branch>,
}

impl Foot {
    /// True when a footer with these parts has something in it. Session time and last activity alone are not worth one.
    pub fn shows(&self, fit: Fit) -> bool {
        let worth = self.model.is_some()
            || self.context.is_some()
            || self.memory.is_some()
            || self.cost.is_some()
            || self.changes.is_some()
            || self.plan.is_some()
            || self.branch.is_some();
        worth
            && ((self.model.is_some() && fit.model)
                || self.context.is_some()
                || (self.elapsed.is_some() && fit.elapsed)
                || (self.memory.is_some() && fit.memory)
                || (self.cost.is_some() && fit.cost)
                || (self.changes.is_some() && fit.changes)
                || (self.changes.is_some_and(|(files, _, _)| files > 0) && fit.review)
                || (self.age.is_some() && fit.age)
                || (self.plan.is_some() && fit.plan)
                || (self.branch.is_some() && fit.branch))
    }
}

/// Which parts a footer of one width shows: the released app's container widths.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    pub elapsed: bool,
    pub cost: bool,
    pub memory: bool,
    pub age: bool,
    pub plan: bool,
    pub changes: bool,
    pub files: bool,
    pub review: bool,
    pub model: bool,
    pub branch: bool,
    pub sync: bool,
    pub branch_share: f32,
}

impl Fit {
    /// The parts of a footer `width` wide.
    pub fn of(width: f32) -> Self {
        Self {
            elapsed: width > 780.0,
            cost: width > 620.0,
            memory: width > 980.0,
            age: width > 980.0,
            plan: width > 520.0,
            changes: width > 500.0,
            files: width > 780.0,
            review: width > 380.0,
            model: width > 380.0,
            branch: width > 380.0,
            sync: width > 500.0,
            branch_share: if width > 620.0 { 0.28 } else { 0.22 },
        }
    }
}

/// The session time: "<1m", "5m", "1h 05m", "2d 3h".
pub fn session_length(ms: u64) -> String {
    let minutes = ms / 60_000;
    let hours = minutes / 60;
    match (minutes, hours) {
        (0, _) => "<1m".into(),
        (_, 0) => format!("{minutes}m"),
        (_, 1..=23) => format!("{hours}h {:02}m", minutes % 60),
        _ => format!("{}d {}h", hours / 24, hours % 24),
    }
}

/// An age: "12s", "4m", "3h", "2d".
pub fn age(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3_599 => format!("{}m", seconds / 60),
        3_600..=172_799 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// The footer of an agent pane; None for a shell. `plan` is the agent's to-do progress.
pub fn foot(
    pane: &Pane,
    status: Option<&StatusInfo>,
    git: Option<&PaneGitStatus>,
    plan: Option<(usize, usize)>,
    now_ms: u64,
) -> Option<Foot> {
    pane.kind.agent()?;
    let mut foot = Foot {
        elapsed: pane
            .launch
            .as_ref()
            .filter(|_| !pane.ended())
            .map(|launch| session_length(now_ms.saturating_sub(launch.started_at))),
        plan,
        ..Foot::default()
    };
    if let Some(status) = status {
        foot.model = status.model_name.clone();
        foot.context = status.context_percent;
        foot.cost = status.cost_usd.map(|cost| format!("${cost:.2}"));
        foot.age = u64::try_from(status.received_at)
            .ok()
            .map(|at| age(now_ms.saturating_sub(at)));
    }
    if let Some(PaneGitStatus::Ready(repository)) = git {
        let info = &repository.info;
        let added = info.files.iter().filter_map(|file| file.added).sum();
        let removed = info.files.iter().filter_map(|file| file.removed).sum();
        foot.changes = Some((info.files.len(), added, removed));
        foot.branch = info.branch.clone().map(|name| {
            let mut sync = Vec::new();
            if info.ahead > 0 {
                sync.push(format!("↑{}", info.ahead));
            }
            if info.behind > 0 {
                sync.push(format!("↓{}", info.behind));
            }
            Branch {
                name,
                sync: sync.join(" "),
            }
        });
    }
    Some(foot)
}
