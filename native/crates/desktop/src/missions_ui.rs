//! The Missions layout's state: the engine it reads and commands, the mission list and selection, the New mission form, the
//! confirmation waiting for an answer, and when the list may be read again. Drawing is in `view::missions`; the rules are in the
//! submodules.

pub mod board;
pub mod gate;
pub mod service;
pub mod wizard;

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dawsha_missions::engine::MissionEngine;
use dawsha_missions::view::MissionView;

use self::gate::Ask;
use self::wizard::WizardDraft;

/// How long the list stays as it is before it is read again, as the Electron window waits.
pub const REFRESH_EVERY: Duration = Duration::from_secs(4);

/// The tabs under a mission's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MissionTab {
    #[default]
    Tasks,
    Review,
    Activity,
    SharedState,
}

impl MissionTab {
    /// Every tab, in the order they are shown.
    pub const ALL: [MissionTab; 4] = [
        MissionTab::Tasks,
        MissionTab::Review,
        MissionTab::Activity,
        MissionTab::SharedState,
    ];

    /// The tab's label.
    pub fn label(self) -> &'static str {
        match self {
            MissionTab::Tasks => "Tasks",
            MissionTab::Review => "Review",
            MissionTab::Activity => "Activity",
            MissionTab::SharedState => "Shared state",
        }
    }
}

/// The engine, shared with the background reads and commands that run off the window's thread.
#[derive(Clone)]
pub struct Engine(pub Arc<MissionEngine>);

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Engine")
    }
}

/// What a successful list read hands back: the engine it used and the missions it read.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub engine: Engine,
    pub missions: Vec<MissionView>,
}

/// The New mission form: what was typed, whether it is being saved, and why it could not be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardState {
    pub draft: WizardDraft,
    pub saving: bool,
    pub error: Option<String>,
}

/// Everything the Missions layout keeps between frames.
#[derive(Default)]
pub struct MissionsState {
    /// The engine, once it has been started by the first read or a save.
    pub engine: Option<Engine>,
    /// The recent folders the engine's permit checks, kept current on every read.
    pub folders: Arc<Mutex<Vec<String>>>,
    /// The missions as they were last read, newest first.
    pub missions: Vec<MissionView>,
    /// Whether a list has ever arrived.
    pub loaded: bool,
    /// Why the list could not be read; the window offers Try again.
    pub error: Option<String>,
    /// The mission shown, by id.
    pub selected: Option<String>,
    /// The task whose details are shown, by its index in the plan.
    pub task: usize,
    /// The tab under the header.
    pub tab: MissionTab,
    /// Whether a read or a save is running.
    pub busy: bool,
    /// The earliest moment the list is read again.
    pub next_refresh: Option<Instant>,
    /// The New mission form, while it is open.
    pub wizard: Option<WizardState>,
    /// The command waiting for the person to confirm.
    pub ask: Option<Ask>,
    /// The result of the last command, shown above the board.
    pub notice: Option<String>,
}

impl MissionsState {
    /// The mission shown: the selected one, or the first when the selection is gone.
    pub fn current(&self) -> Option<&MissionView> {
        self.selected
            .as_deref()
            .and_then(|id| self.missions.iter().find(|m| m.id == id))
            .or_else(|| self.missions.first())
    }

    /// Whether the list may be read now: nothing is running, no form is open and no read failed.
    pub fn refresh_due(&self, now: Instant) -> bool {
        refresh_due(
            self.next_refresh,
            now,
            self.busy || self.error.is_some(),
            self.wizard.is_some(),
        )
    }
}

/// Whether a list read may start: it is not running, nothing blocks it, and the throttle has passed.
pub fn refresh_due(next: Option<Instant>, now: Instant, blocked: bool, form_open: bool) -> bool {
    !blocked && !form_open && next.is_none_or(|at| now >= at)
}
