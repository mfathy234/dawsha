//! The Codex and Antigravity limit readings, read on one background thread. The window asks once a minute; the readers keep their
//! own holds, so a request inside a hold reads nothing. The program that runs `agy usage` is found the way Missions finds the
//! worker CLIs, and `DAWSHA_AGY_COMMAND` names it as in Electron.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use dawsha_agents::agy_limits::run_agy_usage;
use dawsha_agents::other_limits::{KnownLimits, OtherLimits};
use dawsha_agents::scan::codex_home;

use crate::missions_ui::locator::{locate, search_from_env};
use crate::notify::home_dir;
use crate::services::now_millis;

/// How often the readings are asked for.
pub const LIMITS_REFRESH: Duration = Duration::from_secs(60);
/// The environment variable that names Antigravity's program, as the Electron app reads it.
pub const AGY_COMMAND_VAR: &str = "DAWSHA_AGY_COMMAND";

/// The window's handle to the reader thread: one ask sends a request, and each answer is one reading.
struct Worker {
    asks: Sender<()>,
    answers: Receiver<KnownLimits>,
}

/// The readings the window keeps: the thread (started on first use), the latest reading and when it was asked for.
#[derive(Default)]
pub struct OtherLimitsState {
    worker: Option<Worker>,
    /// The latest Codex and Antigravity readings, when one has arrived.
    pub known: Option<KnownLimits>,
    asked_at: Option<Instant>,
}

impl OtherLimitsState {
    /// Collects any reading that arrived and asks again once `LIMITS_REFRESH` has passed. Returns the reading that arrived now, if any.
    pub fn tick(&mut self, now: Instant) -> Option<KnownLimits> {
        if self.worker.is_none() {
            self.worker = spawn_worker();
        }
        let worker = self.worker.as_ref()?;
        let fresh = worker.answers.try_iter().last();
        if let Some(reading) = &fresh {
            self.known = Some(reading.clone());
        }
        let due = self
            .asked_at
            .is_none_or(|at| now.duration_since(at) >= LIMITS_REFRESH);
        if due && worker.asks.send(()).is_ok() {
            self.asked_at = Some(now);
        }
        fresh
    }
}

fn spawn_worker() -> Option<Worker> {
    let (asks, requests) = channel();
    let (answers, replies) = channel();
    std::thread::Builder::new()
        .name("dawsha-limits".into())
        .spawn(move || serve(&requests, &answers))
        .ok()?;
    Some(Worker {
        asks,
        answers: replies,
    })
}

fn serve(requests: &Receiver<()>, answers: &Sender<KnownLimits>) {
    let mut readers = OtherLimits::new();
    while requests.recv().is_ok() {
        if answers.send(read_once(&mut readers)).is_err() {
            break;
        }
    }
}

fn read_once(readers: &mut OtherLimits) -> KnownLimits {
    let lookup = |name: &str| std::env::var(name).ok();
    let home = home_dir(lookup);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home_ref = (!home.as_os_str().is_empty()).then_some(home.as_path());
    let search = search_from_env(&path, &lookup, home_ref);
    let agy = locate(
        "agy",
        crate::settings_more::agy_override().as_deref(),
        &search,
    )
    .ok();
    readers.read(
        codex_home().as_deref(),
        agy.as_deref(),
        now_millis(),
        run_agy_usage,
    )
}
