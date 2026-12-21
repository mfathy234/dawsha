//! The app records of the run service: their state, the events they produce, and how they finish.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::build_lane::LaneGuard;
use crate::configs::ResolvedConfig;
use crate::model::{AppStatus, DebugEvent, OutputCategory, RunApp, RunOptions};
use crate::run_parsers::url_from_output;

const ACTIVE: [AppStatus; 4] = [
    AppStatus::Building,
    AppStatus::Starting,
    AppStatus::Running,
    AppStatus::Stopping,
];
const OUTPUT_KEEP: usize = crate::model::OUTPUT_KEEP_BYTES;
const KEEP_APPS: usize = 24;

/// True while an app still occupies a slot.
pub fn is_active(status: AppStatus) -> bool {
    ACTIVE.contains(&status)
}

/// A one-shot signal set when an app's process has finished.
#[derive(Default)]
pub struct ExitSignal {
    done: Mutex<bool>,
    changed: Condvar,
}

impl ExitSignal {
    fn lock(&self) -> MutexGuard<'_, bool> {
        self.done
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Marks the process as finished.
    pub fn set(&self) {
        *self.lock() = true;
        self.changed.notify_all();
    }

    /// Waits up to `timeout`; true when the process has finished.
    pub fn wait_for(&self, timeout: Duration) -> bool {
        let guard = self.lock();
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, timeout, |done| !*done)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard
    }
}

/// One app with what the service keeps about it.
pub struct Rec {
    pub app: RunApp,
    pub config: ResolvedConfig,
    pub options: RunOptions,
    pub ring: String,
    pub seq: u64,
    pub pid: Option<u32>,
    pub exited: Arc<ExitSignal>,
    pub saw_exit: bool,
    pub stopping: bool,
    pub cancelled: bool,
    pub lane: Option<LaneGuard>,
}

impl Rec {
    /// A record for a new app in the `Starting` state.
    pub fn new(app: RunApp, config: ResolvedConfig, options: RunOptions) -> Self {
        Self {
            app,
            config,
            options,
            ring: String::new(),
            seq: 0,
            pid: None,
            exited: Arc::new(ExitSignal::default()),
            saw_exit: false,
            stopping: false,
            cancelled: false,
            lane: None,
        }
    }

    /// Records output: keeps the tail, bumps the sequence, emits it, and takes the first address the program prints.
    /// Returns true when that address was just learned, so the app list needs publishing.
    pub fn append(
        &mut self,
        text: &str,
        category: OutputCategory,
        events: &mut Vec<DebugEvent>,
    ) -> bool {
        if text.is_empty() {
            return false;
        }
        self.ring.push_str(text);
        if self.ring.len() > OUTPUT_KEEP {
            let mut cut = self.ring.len() - OUTPUT_KEEP;
            while !self.ring.is_char_boundary(cut) {
                cut += 1;
            }
            self.ring.drain(..cut);
        }
        self.seq += text.len() as u64;
        events.push(DebugEvent::Output {
            app_id: self.app.id.clone(),
            text: text.to_string(),
            category,
            seq: self.seq,
        });
        if self.app.url.is_none() {
            if let Some(url) = url_from_output(text) {
                self.app.url = Some(url);
                return true;
            }
        }
        false
    }

    /// Moves the record to `status`, recording an exit code when given.
    pub fn set_status(&mut self, status: AppStatus, exit_code: Option<Option<i32>>) {
        self.app.status = status;
        if let Some(code) = exit_code {
            self.app.exit_code = code;
        }
    }

    /// Marks the process finished once; the app becomes `Exited` after a stop, or `status` otherwise.
    pub fn finish(&mut self, status: AppStatus, exit_code: Option<i32>) {
        if self.saw_exit {
            return;
        }
        self.saw_exit = true;
        self.lane = None;
        let next = if self.app.status == AppStatus::Stopping {
            AppStatus::Exited
        } else {
            status
        };
        self.set_status(next, Some(exit_code));
        self.exited.set();
    }
}

/// The apps of a checkout that are still running, for limit checks.
pub fn active_of(apps: &[Rec]) -> Vec<&Rec> {
    apps.iter()
        .filter(|rec| is_active(rec.app.status))
        .collect()
}

/// Forgets the oldest finished apps once more than `KEEP_APPS` are kept.
pub fn prune_finished(apps: &mut Vec<Rec>) {
    let mut index = 0;
    while apps.len() > KEEP_APPS && index < apps.len() {
        if is_active(apps[index].app.status) {
            index += 1;
        } else {
            apps.remove(index);
        }
    }
}

/// The app list event.
pub fn apps_event(apps: &[Rec]) -> DebugEvent {
    DebugEvent::Apps(apps.iter().map(|rec| rec.app.clone()).collect())
}
