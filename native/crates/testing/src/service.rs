//! Owns discovery, runs and coverage for every project the app has open. A run executes on its own thread and reports through the event sink.

use crate::coverage::{coverage_for, CoverageMap};
use crate::detect::detect_tests;
use crate::exec::{CancelToken, TestExec};
use crate::lane::BuildLane;
use crate::model::{CoverageRead, Discovery, TestCase, TestEvent, TestRunRequest, TestScope};
use crate::parse_common::truncate_chars;
use crate::safety::normalize_folder;
use crate::selection::resolve_selection;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const RUN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub(crate) const DISCOVER_TIMEOUT: Duration = Duration::from_secs(3 * 60);
pub(crate) const BATCH: usize = 200;
pub(crate) const MAX_TESTS: usize = 20_000;
pub(crate) const STOPPED: &str = "Test discovery was stopped.";
const ERROR_LINES: usize = 6;
const ERROR_CHARS: usize = 800;

/// Receives what runs report.
pub type EventSink = Arc<dyn Fn(TestEvent) + Send + Sync>;
/// Says which Python interpreter to start.
pub type PythonResolver = Arc<dyn Fn() -> String + Send + Sync>;

/// A run in flight: its folder and the token that ends it.
pub(crate) struct ActiveRun {
    pub(crate) folder: String,
    pub(crate) cancel: CancelToken,
}

/// Merged coverage of one folder and when it was merged, in epoch milliseconds.
pub(crate) struct CoverageEntry {
    pub(crate) map: CoverageMap,
    pub(crate) at: i64,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) active: HashMap<String, ActiveRun>,
    pub(crate) coverage: HashMap<String, CoverageEntry>,
    pub(crate) discovered: HashMap<String, HashMap<String, TestCase>>,
    pub(crate) discoveries: HashMap<u64, CancelToken>,
    pub(crate) next_discovery: u64,
    pub(crate) runs: Vec<JoinHandle<()>>,
}

/// The shared parts of the service, held by the service and by each run's thread.
pub(crate) struct Core {
    pub(crate) exec: Arc<dyn TestExec>,
    pub(crate) data_root: PathBuf,
    pub(crate) emit: EventSink,
    pub(crate) node: String,
    pub(crate) python: PythonResolver,
    pub(crate) lane: Arc<BuildLane>,
    pub(crate) state: Mutex<State>,
    pub(crate) idle: Condvar,
}

/// Discovers, runs and measures the tests of the projects the app has open.
pub struct TestingService {
    core: Arc<Core>,
}

pub(crate) fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// The last few non-empty lines of a command's output, capped in length, for a message to the person.
pub(crate) fn error_text(text: &str) -> String {
    let lines: Vec<&str> = text
        .trim()
        .lines()
        .filter(|line| !line.is_empty())
        .collect();
    let tail = lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n");
    truncate_chars(&tail, ERROR_CHARS)
}

/// The first of two outputs that has text, as the app reads them (`stdout || stderr`).
pub(crate) fn first_text<'a>(primary: &'a str, fallback: &'a str) -> &'a str {
    if primary.is_empty() {
        fallback
    } else {
        primary
    }
}

impl TestingService {
    /// A service that runs commands through `exec`, keeps its data under `data_root` and reports through `emit`.
    pub fn new(
        exec: Arc<dyn TestExec>,
        data_root: PathBuf,
        emit: EventSink,
        node: &str,
        python: PythonResolver,
        lane: Arc<BuildLane>,
    ) -> Self {
        Self {
            core: Arc::new(Core {
                exec,
                data_root,
                emit,
                node: node.to_owned(),
                python,
                lane,
                state: Mutex::new(State::default()),
                idle: Condvar::new(),
            }),
        }
    }

    /// Finds the tests of a folder without running them, and remembers them for later selections.
    pub fn discover(&self, folder: &str) -> Result<Discovery, String> {
        let token = CancelToken::new();
        let id = {
            let mut state = lock(&self.core.state);
            state.next_discovery += 1;
            let id = state.next_discovery;
            state.discoveries.insert(id, token.clone());
            id
        };
        let found = self.core.discover_in(folder, &token);
        let mut state = lock(&self.core.state);
        state.discoveries.remove(&id);
        self.core.idle.notify_all();
        found
    }

    /// Starts a run on its own thread. Refused when the folder already has one, or the selection was not discovered.
    pub fn run(&self, requested: TestRunRequest) -> Result<(), String> {
        if lock(&self.core.state)
            .active
            .values()
            .any(|run| run.folder == requested.folder)
        {
            return Err("Tests are already running here.".to_owned());
        }
        let known = lock(&self.core.state)
            .discovered
            .get(&normalize_folder(&requested.folder))
            .cloned();
        let request = match &requested.scope {
            TestScope::Ids(ids) => {
                let selection = resolve_selection(
                    Path::new(&requested.folder),
                    known.as_ref(),
                    ids,
                    &requested.whole_files,
                )?;
                TestRunRequest {
                    tests: selection.tests,
                    whole_files: selection.whole_files,
                    ..requested
                }
            }
            TestScope::All => {
                let tests = requested
                    .tests
                    .iter()
                    .filter(|test| known.as_ref().is_some_and(|map| map.contains_key(&test.id)))
                    .cloned()
                    .collect();
                TestRunRequest {
                    tests,
                    whole_files: Vec::new(),
                    ..requested
                }
            }
        };
        let cancel = CancelToken::new();
        lock(&self.core.state).active.insert(
            request.run_id.clone(),
            ActiveRun {
                folder: request.folder.clone(),
                cancel: cancel.clone(),
            },
        );
        let core = Arc::clone(&self.core);
        let handle = thread::spawn(move || {
            core.execute(&request, &cancel);
            lock(&core.state).active.remove(&request.run_id);
        });
        lock(&self.core.state).runs.push(handle);
        Ok(())
    }

    /// Asks a run to stop. Unknown run ids are ignored.
    pub fn cancel(&self, run_id: &str) {
        if let Some(run) = lock(&self.core.state).active.get(run_id) {
            run.cancel.cancel();
        }
    }

    /// Stops every run and discovery, and waits for them to end.
    pub fn close_all(&self) {
        let runs = {
            let mut state = lock(&self.core.state);
            for run in state.active.values() {
                run.cancel.cancel();
            }
            for token in state.discoveries.values() {
                token.cancel();
            }
            std::mem::take(&mut state.runs)
        };
        let mut state = lock(&self.core.state);
        while !state.discoveries.is_empty() {
            state = self
                .core
                .idle
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
        drop(state);
        for handle in runs {
            let _ = handle.join();
        }
    }

    /// Whether any run is in flight.
    pub fn has_active(&self) -> bool {
        !lock(&self.core.state).active.is_empty()
    }

    /// The coverage of one project-relative file, from the last run of the folder with coverage on.
    pub fn coverage(&self, folder: &str, path: &str) -> Result<CoverageRead, String> {
        let state = lock(&self.core.state);
        let Some(known) = state.coverage.get(folder) else {
            return Err("Run the tests with coverage on to see which lines they cover.".to_owned());
        };
        Ok(CoverageRead {
            lines: coverage_for(&known.map, path, folder),
            updated_at: known.at,
        })
    }

    /// The private folder a project's reports and build output go to, named by a hash of the folder.
    pub fn data_dir(&self, folder: &str) -> PathBuf {
        self.core.data_dir(folder)
    }
}

impl Core {
    pub(crate) fn data_dir(&self, folder: &str) -> PathBuf {
        let digest = Sha1::digest(normalize_folder(folder).as_bytes());
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        self.data_root.join(&hex[..12])
    }

    pub(crate) fn remember(&self, folder: &str, tests: &[TestCase]) {
        if let Some(known) = lock(&self.state)
            .discovered
            .get_mut(&normalize_folder(folder))
        {
            for test in tests {
                known.insert(test.id.clone(), test.clone());
            }
        }
    }

    pub(crate) fn detect(&self, folder: &str) -> crate::detect::Detection {
        detect_tests(Path::new(folder))
    }
}
