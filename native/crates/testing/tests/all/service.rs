//! The testing service end to end with a fake runner: discovery, runs, cancel, coverage, folder keys and the build lane.

use dawsha_testing::exec::{CommandSpec, ExecOptions, ExecResult, TestExec};
use dawsha_testing::lane::BuildLane;
use dawsha_testing::model::{
    TestCase, TestEvent, TestFramework, TestOutcome, TestRunRequest, TestScope,
};
use dawsha_testing::service::{EventSink, PythonResolver, TestingService};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::support::{fixtures, wait_until, FakeExec, TempTree};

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
