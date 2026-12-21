//! The testing service end to end with a fake runner: discovery, runs, cancel, coverage, folder keys and the build lane.

use dawsha_testing::exec::{CancelToken, CommandSpec, ExecOptions, ExecResult, TestExec};
use dawsha_testing::lane::BuildLane;
use dawsha_testing::model::{
    TestCase, TestEvent, TestFramework, TestOutcome, TestRunRequest, TestScope,
};
use dawsha_testing::service::{EventSink, PythonResolver, TestingService};
use dawsha_testing::system_exec::SystemExec;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

mod support;
use support::{fixtures, wait_until, FakeExec, TempTree};

const SDK: &str = "<Project><ItemGroup><PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17\" /></ItemGroup></Project>";

struct Harness {
    service: TestingService,
    events: Arc<Mutex<Vec<TestEvent>>>,
}

impl Harness {
    fn new(exec: Arc<dyn TestExec>, data: PathBuf) -> Self {
        let events: Arc<Mutex<Vec<TestEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let emit: EventSink =
            Arc::new(move |event| sink.lock().map(|mut list| list.push(event)).unwrap_or(()));
        let python: PythonResolver = Arc::new(|| "python3".to_owned());
        let service = TestingService::new(
            exec,
            data,
            emit,
            "node",
            python,
            Arc::new(BuildLane::default()),
        );
        Self { service, events }
    }

    fn events(&self) -> Vec<TestEvent> {
        self.events
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    fn done(&self) -> Option<dawsha_testing::model::RunDone> {
        self.events().into_iter().find_map(|event| event.done)
    }

    fn wait_done(&self) -> bool {
        wait_until(Duration::from_secs(20), || self.done().is_some())
    }
}

fn project(tree: &TempTree) {
    tree.write("proj/tests/Shop.Api.Tests/Shop.Api.Tests.csproj", SDK);
    tree.write(
        "proj/tests/Shop.Api.Tests/OrdersControllerTests.cs",
        "public class OrdersControllerTests\n{\n    [Fact]\n    public void Get_sums_line_totals()\n    {\n    }\n}\n",
    );
    tree.write(
        "proj/package.json",
        "{\"devDependencies\":{\"vitest\":\"3.0.0\"}}",
    );
}

fn stub(tree: &TempTree) -> PathBuf {
    tree.copy_fixtures(&fixtures(), "stub");
    tree.path("stub")
}

fn runs_log(stub: &std::path::Path) -> String {
    fs::read_to_string(stub.join("runs.log")).unwrap_or_default()
}

fn scope_all(folder: &str, run_id: &str, coverage: bool) -> TestRunRequest {
    TestRunRequest {
        folder: folder.to_owned(),
        run_id: run_id.to_owned(),
        scope: TestScope::All,
        coverage,
        tests: Vec::new(),
        whole_files: Vec::new(),
    }
}

#[test]
fn discovery_lists_dotnet_and_vitest_tests_with_their_locations() {
    let tree = TempTree::new("disc");
    project(&tree);
    let stub = stub(&tree);
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    let found = harness
        .service
        .discover(&tree.path("proj").to_string_lossy())
        .expect("discovered");
    assert_eq!(
        found.frameworks,
        vec![TestFramework::Dotnet, TestFramework::Vitest]
    );
    let sums = found
        .tests
        .iter()
        .find(|t| t.name == "Get_sums_line_totals")
        .expect("dotnet test");
    assert_eq!(
        sums.file.as_deref(),
        Some("tests/Shop.Api.Tests/OrdersControllerTests.cs")
    );
    assert_eq!(sums.line, Some(4));
    assert_eq!(sums.project.as_deref(), Some("Shop.Api.Tests"));
    assert_eq!(sums.group, "OrdersControllerTests");
    assert_eq!(
        found
            .tests
            .iter()
            .filter(|t| t.framework == TestFramework::Vitest)
            .count(),
        3
    );
    assert!(runs_log(&stub).contains("--list-tests"));
}

#[test]
fn an_empty_project_is_reported_without_running_anything() {
    let tree = TempTree::new("empty");
    tree.write("empty/readme.txt", "nothing");
    let stub = stub(&tree);
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    let found = harness
        .service
        .discover(&tree.path("empty").to_string_lossy())
        .expect("discovered");
    assert!(found.tests.is_empty());
    assert!(found.frameworks.is_empty());
    assert!(!found.truncated);
    assert!(runs_log(&stub).is_empty());
}

#[test]
fn a_run_streams_results_adds_unknown_tests_and_keeps_coverage() {
    let tree = TempTree::new("run");
    project(&tree);
    let stub = stub(&tree);
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    let folder = tree.path("proj").to_string_lossy().into_owned();
    harness.service.discover(&folder).expect("discovered");
    let known = TestCase {
        file: Some("tests/Shop.Api.Tests/OrdersControllerTests.cs".to_owned()),
        project: Some("Shop.Api.Tests".to_owned()),
        ..TestCase::new(
            "Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals",
            TestFramework::Dotnet,
            "Get_sums_line_totals",
            "OrdersControllerTests",
        )
    };
    let request = TestRunRequest {
        folder: folder.clone(),
        run_id: "r1".to_owned(),
        scope: TestScope::Ids(vec![known.id.clone()]),
        coverage: true,
        tests: vec![known.clone()],
        whole_files: Vec::new(),
    };
    harness.service.run(request).expect("started");
    assert!(harness.wait_done());
    let results: Vec<_> = harness
        .events()
        .into_iter()
        .filter_map(|e| e.results)
        .flatten()
        .collect();
    let failed = results.iter().find(|r| r.id == known.id).expect("result");
    assert_eq!(failed.outcome, TestOutcome::Fail);
    assert_eq!(failed.expected.as_deref(), Some("124.00"));
    assert_eq!(failed.actual.as_deref(), Some("81.50"));
    assert!(harness
        .events()
        .iter()
        .any(|e| e.found.as_ref().is_some_and(|f| !f.is_empty())));
    let done = harness.done().expect("done");
    assert!(done.ok && done.coverage);
    let log = runs_log(&stub);
    assert!(log.contains(
        "--filter FullyQualifiedName~Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals"
    ));
    assert!(log.contains("--artifacts-path"));
    assert!(log.contains("XPlat Code Coverage"));
    let coverage = harness
        .service
        .coverage(&folder, "src/Shop.Api/OrdersController.cs")
        .expect("coverage");
    let lines: Vec<(u32, u64, bool)> = coverage
        .lines
        .iter()
        .map(|row| (row.line, row.hits, row.partial))
        .collect();
    assert_eq!(lines, vec![(10, 3, false), (11, 1, true), (12, 0, false)]);
}

#[test]
fn coverage_is_refused_until_a_run_with_coverage_has_finished() {
    let tree = TempTree::new("nocov");
    let stub = stub(&tree);
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    assert!(harness
        .service
        .coverage(&tree.path("proj").to_string_lossy(), "a.cs")
        .is_err());
}

#[test]
fn a_second_run_in_the_same_folder_is_refused_and_cancel_ends_the_first() {
    let tree = TempTree::new("cancel");
    project(&tree);
    let stub = stub(&tree);
    fs::write(stub.join("delay-ms.txt"), "5000").expect("delay");
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    let folder = tree.path("proj").to_string_lossy().into_owned();
    harness
        .service
        .run(scope_all(&folder, "slow", false))
        .expect("started");
    assert!(harness
        .service
        .run(scope_all(&folder, "second", false))
        .is_err());
    harness.service.cancel("slow");
    assert!(harness.wait_done());
    let done = harness.done().expect("done");
    assert!(!done.ok && done.cancelled);
    assert!(!harness.service.has_active());
}

#[test]
fn a_failed_command_says_why_the_run_failed() {
    let tree = TempTree::new("failmsg");
    project(&tree);
    let stub = stub(&tree);
    fs::write(stub.join("fail.txt"), "dotnet is not installed").expect("fail");
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    harness
        .service
        .run(scope_all(
            &tree.path("proj").to_string_lossy(),
            "bad",
            false,
        ))
        .expect("started");
    assert!(harness.wait_done());
    let error = harness
        .done()
        .and_then(|done| done.error)
        .unwrap_or_default();
    assert!(error.contains("dotnet is not installed"), "{error}");
}

#[test]
fn a_selection_that_was_not_discovered_is_refused() {
    let tree = TempTree::new("evil");
    project(&tree);
    let stub = stub(&tree);
    let harness = Harness::new(Arc::new(FakeExec::new(&stub)), tree.path("data"));
    let request = TestRunRequest {
        folder: tree.path("proj").to_string_lossy().into_owned(),
        run_id: "r".to_owned(),
        scope: TestScope::Ids(vec!["Evil.Test".to_owned()]),
        coverage: false,
        tests: vec![TestCase::new("Evil.Test", TestFramework::Dotnet, "x", "g")],
        whole_files: Vec::new(),
    };
    assert!(harness.service.run(request).is_err());
}

#[test]
fn discovery_in_flight_is_stopped_on_close_and_close_waits_for_it() {
    let tree = TempTree::new("closing");
    project(&tree);
    let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let exec: Arc<dyn TestExec> = Arc::new(BlockingExec {
        started: Arc::clone(&started),
    });
    let harness = Harness::new(exec, tree.path("data"));
    let folder = tree.path("proj").to_string_lossy().into_owned();
    let outcome = thread::scope(|scope| {
        let pending = scope.spawn(|| harness.service.discover(&folder));
        wait_until(Duration::from_secs(10), || {
            started.load(std::sync::atomic::Ordering::SeqCst)
        });
        harness.service.close_all();
        pending.join().expect("discovery thread")
    });
    assert!(outcome.is_err());
}

/// Blocks each command until it is cancelled, to hold a discovery open.
struct BlockingExec {
    started: Arc<std::sync::atomic::AtomicBool>,
}

impl TestExec for BlockingExec {
    fn run(&self, _command: &CommandSpec, options: &ExecOptions) -> ExecResult {
        self.started
            .store(true, std::sync::atomic::Ordering::SeqCst);
        while !options.cancel.is_cancelled() {
            thread::sleep(Duration::from_millis(10));
        }
        ExecResult {
            cancelled: true,
            ..ExecResult::default()
        }
    }
}

#[test]
fn folders_that_differ_only_by_case_keep_separate_data_folders() {
    let tree = TempTree::new("keys");
    let harness = Harness::new(Arc::new(FakeExec::new(tree.root())), tree.path("data"));
    let dir = |folder: &str| harness.service.data_dir(folder);
    assert_ne!(dir("/work/App"), dir("/work/app"));
    assert_eq!(dir("/work/App"), dir("/work/App/"));
}

/// Answers the dotnet list and writes the given TRX rows for each run.
struct DotnetExec {
    rows: Vec<(String, String)>,
    code: i32,
}

impl TestExec for DotnetExec {
    fn run(&self, command: &CommandSpec, _options: &ExecOptions) -> ExecResult {
        if command.args.iter().any(|arg| arg == "--list-tests") {
            return ExecResult {
                code: Some(0),
                stdout:
                    "The following Tests are available:\n    A.Tests.T.One\n    B.Tests.T.Two\n"
                        .to_owned(),
                ..ExecResult::default()
            };
        }
        let at = command
            .args
            .iter()
            .position(|arg| arg == "--results-directory");
        if let Some(dir) = at.and_then(|index| command.args.get(index + 1)) {
            let dir = PathBuf::from(dir);
            let _ = fs::create_dir_all(&dir);
            for (name, outcome) in &self.rows {
                let trx = format!("<TestRun xmlns=\"http://microsoft.com/schemas/VisualStudio/TeamTest/2010\"><Results><UnitTestResult testId=\"t\" testName=\"{name}\" duration=\"00:00:00.001\" outcome=\"{outcome}\" /></Results></TestRun>");
                let _ = fs::write(dir.join(format!("{}.trx", name.replace('.', "_"))), trx);
            }
        }
        ExecResult {
            code: Some(self.code),
            ..ExecResult::default()
        }
    }
}

fn dotnet_project(tree: &TempTree, projects: &[&str]) -> String {
    for name in projects {
        tree.write(&format!("multi/{name}/{name}.csproj"), SDK);
    }
    tree.path("multi").to_string_lossy().into_owned()
}

#[test]
fn several_dotnet_projects_merge_their_reports_and_the_exit_status_is_reconciled() {
    for outcome in ["Passed", "Failed"] {
        let tree = TempTree::new("multi");
        let folder = dotnet_project(&tree, &["A.Tests", "B.Tests"]);
        tree.write("multi/All.sln", "");
        let exec = DotnetExec {
            rows: vec![
                ("A.Tests.T.One".to_owned(), "Passed".to_owned()),
                ("B.Tests.T.Two".to_owned(), outcome.to_owned()),
            ],
            code: if outcome == "Failed" { 1 } else { 0 },
        };
        let harness = Harness::new(Arc::new(exec), tree.path("data"));
        harness
            .service
            .run(scope_all(&folder, &format!("m-{outcome}"), false))
            .expect("started");
        assert!(harness.wait_done());
        let results: Vec<_> = harness
            .events()
            .into_iter()
            .filter_map(|e| e.results)
            .flatten()
            .collect();
        let mut ids: Vec<&str> = results.iter().map(|r| r.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, vec!["A.Tests.T.One", "B.Tests.T.Two"]);
        let second = results
            .iter()
            .find(|r| r.id == "B.Tests.T.Two")
            .map(|r| r.outcome);
        assert_eq!(
            second,
            Some(if outcome == "Failed" {
                TestOutcome::Fail
            } else {
                TestOutcome::Pass
            })
        );
        assert!(harness.done().is_some_and(|done| done.ok));
    }
}

#[test]
fn a_failing_exit_with_no_failing_test_is_reported_as_an_error() {
    let tree = TempTree::new("exitcheck");
    let folder = dotnet_project(&tree, &["A.Tests"]);
    let exec = DotnetExec {
        rows: vec![("A.Tests.T.One".to_owned(), "Passed".to_owned())],
        code: 1,
    };
    let harness = Harness::new(Arc::new(exec), tree.path("data"));
    harness
        .service
        .run(scope_all(&folder, "e", false))
        .expect("started");
    assert!(harness.wait_done());
    let done = harness.done().expect("done");
    assert!(!done.ok);
    assert!(done
        .error
        .unwrap_or_default()
        .contains("exited with code 1"));
}

#[test]
fn the_build_lane_runs_one_build_of_a_key_at_a_time_in_order() {
    let lane = Arc::new(BuildLane::default());
    let order = Arc::new(Mutex::new(Vec::new()));
    let first = {
        let (lane, order) = (Arc::clone(&lane), Arc::clone(&order));
        thread::spawn(move || {
            let _guard = lane.acquire("k");
            order.lock().map(|mut list| list.push("a1")).unwrap_or(());
            thread::sleep(Duration::from_millis(40));
            order.lock().map(|mut list| list.push("a2")).unwrap_or(());
        })
    };
    thread::sleep(Duration::from_millis(10));
    let second = {
        let (lane, order) = (Arc::clone(&lane), Arc::clone(&order));
        thread::spawn(move || {
            let _guard = lane.acquire("k");
            order.lock().map(|mut list| list.push("b")).unwrap_or(());
        })
    };
    let other = {
        let (lane, order) = (Arc::clone(&lane), Arc::clone(&order));
        thread::spawn(move || {
            let _guard = lane.acquire("other");
            order.lock().map(|mut list| list.push("o")).unwrap_or(());
        })
    };
    for handle in [first, second, other] {
        handle.join().expect("lane thread");
    }
    let list = order.lock().map(|list| list.clone()).unwrap_or_default();
    let position = |name: &str| {
        list.iter()
            .position(|item| *item == name)
            .unwrap_or(usize::MAX)
    };
    assert!(position("b") > position("a2"));
    assert!(position("o") < position("a2"));
    assert!(!lane.busy("k"));
}

#[test]
fn the_lane_treats_folder_spellings_with_slashes_as_one_key() {
    assert_eq!(
        dawsha_testing::lane::lane_key("C:\\Work\\App\\"),
        dawsha_testing::lane::lane_key("c:/work/app")
    );
}

#[test]
fn the_real_runner_reports_a_program_that_is_not_there() {
    let tree = TempTree::new("missing");
    let command = CommandSpec {
        program: "dawsha-testing-no-such-program".to_owned(),
        args: Vec::new(),
        env: Vec::new(),
        cwd: tree.root().to_path_buf(),
    };
    let options = ExecOptions {
        cancel: CancelToken::new(),
        timeout: Duration::from_secs(5),
    };
    let result = SystemExec.run(&command, &options);
    assert!(result
        .error
        .unwrap_or_default()
        .contains("was not found on this computer"));
}
