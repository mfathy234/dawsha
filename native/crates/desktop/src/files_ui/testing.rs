//! The Files screen's discovered tests, run status, results and coverage summary.

use dawsha_testing::model::{TestCase, TestEvent, TestOutcome, TestResult};
use dawsha_testing::service::TestingService;
use dawsha_testing::{exec::TestExec, lane::BuildLane, system_exec::SystemExec};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Test results shown in the Files screen.
#[derive(Default)]
pub struct TestingState {
    /// Tests in discovery order.
    pub tests: Vec<TestCase>,
    /// Latest result for each test id.
    pub results: HashMap<String, TestResult>,
    /// Whether a runner is active.
    pub running: bool,
    /// Whether discovery is active.
    pub discovering: bool,
    /// Coverage was requested for the current run.
    pub coverage: bool,
    /// A status or error from discovery or a run.
    pub message: Option<String>,
    /// The active run identifier, when running.
    pub run_id: Option<String>,
    /// The percentage of covered executable lines, when available.
    pub covered_percent: Option<u64>,
    /// Covered executable lines in the latest coverage report.
    pub covered_lines: usize,
    /// Executable lines in the latest coverage report.
    pub total_lines: usize,
    pub(crate) service: Option<Arc<TestingService>>,
    pub(crate) events: Arc<Mutex<Vec<TestEvent>>>,
}

impl TestingState {
    /// Creates the project test service on first use, with events queued for the Files tick.
    pub fn service(&mut self) -> Arc<TestingService> {
        if let Some(service) = &self.service {
            return Arc::clone(service);
        }
        let events = Arc::clone(&self.events);
        let sink = Arc::new(move |event| {
            if let Ok(mut queue) = events.lock() {
                queue.push(event);
            }
        });
        let service = Arc::new(TestingService::new(
            Arc::new(SystemExec) as Arc<dyn TestExec>,
            data_root().join("testing"),
            sink,
            &std::env::var("DAWSHA_NATIVE_NODE").unwrap_or_else(|_| "node".to_owned()),
            Arc::new(dawsha_testing::python::resolve_python),
            Arc::new(BuildLane::default()),
        ));
        self.service = Some(Arc::clone(&service));
        service
    }

    /// Adds newly discovered tests while preserving existing results for matching ids.
    pub fn add_tests(&mut self, tests: Vec<TestCase>) {
        self.tests = tests;
        self.results
            .retain(|id, _| self.tests.iter().any(|test| &test.id == id));
    }

    /// Replaces results for the tests reported by a runner.
    pub fn apply_results(&mut self, results: Vec<TestResult>) {
        for result in results {
            self.results.insert(result.id.clone(), result);
        }
    }

    /// The ids of tests whose latest result failed.
    pub fn failed_ids(&self) -> Vec<String> {
        self.tests
            .iter()
            .filter(|test| {
                self.results
                    .get(&test.id)
                    .is_some_and(|result| result.outcome == TestOutcome::Fail)
            })
            .map(|test| test.id.clone())
            .collect()
    }

    /// The number of passing, failing and skipped test results.
    pub fn summary(&self) -> (usize, usize, usize) {
        self.results.values().fold((0, 0, 0), |mut counts, result| {
            match result.outcome {
                TestOutcome::Pass => counts.0 += 1,
                TestOutcome::Fail => counts.1 += 1,
                TestOutcome::Skip => counts.2 += 1,
            }
            counts
        })
    }

    /// Updates the visible coverage totals from per-file reports.
    pub fn set_coverage_lines(&mut self, lines: &[dawsha_testing::model::TestCoverageLine]) {
        self.total_lines = lines.len();
        self.covered_lines = lines.iter().filter(|line| line.hits > 0).count();
        self.covered_percent = (!lines.is_empty()).then(|| {
            let covered = u128::try_from(self.covered_lines).unwrap_or(0);
            let total = u128::try_from(self.total_lines).unwrap_or(1);
            u64::try_from((covered * 100 + total / 2) / total).unwrap_or(0)
        });
    }

    /// Applies one service event to the visible run state.
    pub fn apply_event(&mut self, event: TestEvent) {
        if self.run_id.as_deref() != Some(event.run_id.as_str()) {
            return;
        }
        if let Some(results) = event.results {
            self.apply_results(results);
        }
        if let Some(found) = event.found {
            self.tests.extend(found);
        }
        if let Some(note) = event.note {
            self.message = Some(note);
        }
        if let Some(done) = event.done {
            self.running = false;
            self.run_id = None;
            self.coverage = done.coverage;
            self.message = done
                .error
                .or_else(|| done.cancelled.then(|| "Test run stopped.".to_owned()));
        }
    }
}

fn data_root() -> std::path::PathBuf {
    // The native app keeps its own data folder, apart from the Electron app's.
    dawsha_supervisor::paths::data_dir()
}
