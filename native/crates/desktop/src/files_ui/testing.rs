//! The Files screen's discovered tests, run status, results and coverage summary.

use dawsha_testing::model::{TestCase, TestEvent, TestFramework, TestOutcome, TestResult};
use dawsha_testing::service::TestingService;
use dawsha_testing::{exec::TestExec, lane::BuildLane, system_exec::SystemExec};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// How a test, or the worst test under a row, stands. Later values win over earlier ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Status {
    #[default]
    NotRun,
    Skipped,
    Passed,
    Running,
    Failed,
}

/// One row of the tests tree.
#[derive(Debug, Clone, Default)]
pub struct Node {
    pub key: String,
    pub label: String,
    pub line: u32,
    pub status: Status,
    pub children: Vec<Node>,
    /// Every test under this row.
    pub ids: Vec<String>,
    pub ms: Option<u64>,
}

fn child<'a>(nodes: &'a mut Vec<Node>, key: &str, label: impl FnOnce() -> String) -> &'a mut Node {
    let at = match nodes.iter().position(|node| node.key == key) {
        Some(at) => at,
        None => {
            nodes.push(Node {
                key: key.to_owned(),
                label: label(),
                ..Node::default()
            });
            nodes.len() - 1
        }
    };
    &mut nodes[at]
}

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
    /// What the filter field holds.
    pub filter: String,
    /// The row picked in the tree.
    pub selected: String,
    /// The projects and groups that are closed.
    pub collapsed: HashSet<String>,
    /// The tests of the active run that have not reported yet.
    pub pending: HashSet<String>,
    /// What the last run ran; `None` is everything.
    pub last_run: Option<Vec<String>>,
    /// Whether anything has been run.
    pub has_run: bool,
    /// The last row pressed and when, to tell a second press that opens the test.
    pub pressed: Option<(String, std::time::Instant)>,
    /// The files saved since the last rerun, and which save the wait belongs to.
    pub saved: Vec<String>,
    pub save_turn: u64,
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
            self.pending.remove(&result.id);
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

    /// The tests declared in any of the files.
    pub fn ids_in_files(&self, files: &[String]) -> Vec<String> {
        self.tests
            .iter()
            .filter(|test| test.file.as_ref().is_some_and(|file| files.contains(file)))
            .map(|test| test.id.clone())
            .collect()
    }

    fn status(&self, id: &str) -> Status {
        if self.pending.contains(id) {
            return Status::Running;
        }
        match self.results.get(id).map(|result| result.outcome) {
            None => Status::NotRun,
            Some(TestOutcome::Skip) => Status::Skipped,
            Some(TestOutcome::Pass) => Status::Passed,
            Some(TestOutcome::Fail) => Status::Failed,
        }
    }

    /// The tree the view draws: project, then class or file, then test. The filter keeps the tests whose name,
    /// group or file holds it.
    pub fn tree(&self) -> Vec<Node> {
        let needle = self.filter.trim().to_lowercase();
        let mut roots: Vec<Node> = Vec::new();
        for test in &self.tests {
            let file = test.file.as_deref().unwrap_or_default();
            if !needle.is_empty()
                && !format!("{} {} {file}", test.name, test.group)
                    .to_lowercase()
                    .contains(&needle)
            {
                continue;
            }
            let language = match test.framework {
                TestFramework::Dotnet => "C#",
                TestFramework::Vitest => "TypeScript",
                TestFramework::Jest => "JavaScript",
                TestFramework::Pytest => "Python",
            };
            let project = test.project.as_deref();
            let root_key = format!("{}|{language}", project.unwrap_or_default());
            let root = child(&mut roots, &root_key, || match project {
                None if test.framework != TestFramework::Dotnet => language.to_owned(),
                _ => {
                    let name = project
                        .or_else(|| file.split('/').next().filter(|part| !part.is_empty()))
                        .unwrap_or("Tests");
                    format!("{name} ({language})")
                }
            });
            let group = if test.group.is_empty() {
                file
            } else {
                &test.group
            };
            let group_key = format!("{root_key}|{group}");
            let status = self.status(&test.id);
            let held = child(&mut root.children, &group_key, || {
                if group.is_empty() {
                    "Tests".to_owned()
                } else {
                    group.to_owned()
                }
            });
            held.children.push(Node {
                key: test.id.clone(),
                label: test.name.clone(),
                line: test.line.unwrap_or(0),
                status,
                children: Vec::new(),
                ids: vec![test.id.clone()],
                ms: self.results.get(&test.id).map(|result| result.ms),
            });
            held.ids.push(test.id.clone());
            held.status = held.status.max(status);
            root.ids.push(test.id.clone());
            root.status = root.status.max(status);
        }
        roots.sort_by(|a, b| a.label.cmp(&b.label));
        for root in &mut roots {
            root.children.sort_by(|a, b| a.label.cmp(&b.label));
            for group in &mut root.children {
                group
                    .children
                    .sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.label.cmp(&b.label)));
            }
        }
        roots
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
            self.pending.clear();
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
