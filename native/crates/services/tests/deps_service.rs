//! The dependency check and update flow with a fake runner, in temp folders (tests/unit/depsOutdated.test.ts and main/depsService.ts).

mod common;

use std::cell::RefCell;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use common::TempTree;
use dawsha_services::deps_outdated::{display_command, DepsCommand, UpdateTarget};
use dawsha_services::deps_service::{
    timeout_for, DepsRunner, DepsService, RunOutcome, CHECK_TIMEOUT, DOTNET_CHECK_TIMEOUT, GONE,
    UPDATE_TIMEOUT,
};

struct FakeRunner {
    outcomes: Mutex<Vec<RunOutcome>>,
    seen: Mutex<Vec<String>>,
}

impl FakeRunner {
    fn new(outcomes: Vec<RunOutcome>) -> Self {
        Self {
            outcomes: Mutex::new(outcomes),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn commands(&self) -> Vec<String> {
        self.seen.lock().expect("seen").clone()
    }
}

impl DepsRunner for FakeRunner {
    fn run(
        &self,
        command: &DepsCommand,
        _cwd: &Path,
        _timeout: Duration,
        on_data: &mut dyn FnMut(&str),
    ) -> RunOutcome {
        self.seen
            .lock()
            .expect("seen")
            .push(display_command(command));
        on_data("fake output\n");
        let mut outcomes = self.outcomes.lock().expect("outcomes");
        if outcomes.is_empty() {
            return RunOutcome {
                code: Some(0),
                ..RunOutcome::default()
            };
        }
        outcomes.remove(0)
    }
}

fn now() -> i64 {
    42_000
}

fn outcome(code: Option<i32>, stdout: &str, stderr: &str) -> RunOutcome {
    RunOutcome {
        code,
        stdout: stdout.into(),
        stderr: stderr.into(),
        error: None,
    }
}

const NPM_REPORT: &str = r#"{"rxjs":{"current":"7.8.1","wanted":"7.8.2","latest":"7.8.2"},"zod":{"current":"3.22.4","wanted":"3.22.5","latest":"4.0.0"}}"#;

#[test]
fn a_check_reads_the_report_and_caches_it() {
    let tree = TempTree::with_files("deps-check", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![outcome(Some(1), NPM_REPORT, "")]);
    let checked = service
        .check(tree.path(), "npm:package.json", &runner)
        .expect("check");
    assert_eq!(checked.packages.len(), 2);
    assert_eq!(checked.checked_at, 42_000);
    assert_eq!(runner.commands(), vec!["npm outdated --json"]);
    assert_eq!(
        service
            .cached(tree.path(), "npm:package.json")
            .map(|c| c.packages.len()),
        Some(2)
    );
}

#[test]
fn a_failed_check_reports_the_error_line_and_caches_nothing() {
    let tree = TempTree::with_files("deps-fail", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![outcome(Some(2), "", "npm ERR! network down\n")]);
    assert_eq!(
        service.check(tree.path(), "npm:package.json", &runner),
        Err("npm ERR! network down".to_string())
    );
    assert!(service.cached(tree.path(), "npm:package.json").is_none());
}

#[test]
fn a_json_error_from_npm_is_shown_as_the_failure() {
    let tree = TempTree::with_files("deps-json", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![outcome(
        Some(1),
        r#"{"error":{"summary":"registry unreachable"}}"#,
        "",
    )]);
    assert_eq!(
        service.check(tree.path(), "npm:package.json", &runner),
        Err("registry unreachable".to_string())
    );
}

#[test]
fn a_run_error_is_returned_as_is() {
    let tree = TempTree::with_files("deps-run", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![RunOutcome {
        error: Some("npm is not installed.".into()),
        ..RunOutcome::default()
    }]);
    assert_eq!(
        service.check(tree.path(), "npm:package.json", &runner),
        Err("npm is not installed.".to_string())
    );
}

#[test]
fn a_project_that_left_the_folder_asks_for_a_new_scan() {
    let tree = TempTree::with_files("deps-gone", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![]);
    assert_eq!(
        service.check(tree.path(), "npm:other/package.json", &runner),
        Err(GONE.to_string())
    );
    assert!(runner.commands().is_empty());
}

#[test]
fn a_dotnet_check_with_no_rows_shows_the_first_error_line() {
    let tree = TempTree::with_files("deps-dotnet", &[("App.csproj", "<Project/>")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![outcome(
        Some(1),
        "The current project has error NU1101\n",
        "",
    )]);
    assert_eq!(
        service.check(tree.path(), "dotnet:App.csproj", &runner),
        Err("The current project has error NU1101".to_string())
    );
}

#[test]
fn an_update_runs_each_command_and_clears_the_cache() {
    let tree = TempTree::with_files("deps-update", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let check = FakeRunner::new(vec![outcome(Some(1), NPM_REPORT, "")]);
    service
        .check(tree.path(), "npm:package.json", &check)
        .expect("check");
    let runner = FakeRunner::new(vec![outcome(Some(0), "", "")]);
    let streamed = RefCell::new(String::new());
    let shown = service
        .update(
            tree.path(),
            "npm:package.json",
            &[UpdateTarget {
                name: "zod".into(),
                version: "4.0.0".into(),
            }],
            &runner,
            &mut |text| streamed.borrow_mut().push_str(text),
        )
        .expect("update");
    assert_eq!(shown, vec!["npm install zod@4.0.0"]);
    assert_eq!(runner.commands(), vec!["npm install zod@4.0.0"]);
    assert!(streamed.borrow().starts_with("$ npm install zod@4.0.0\n"));
    assert!(service.cached(tree.path(), "npm:package.json").is_none());
}

#[test]
fn a_failed_update_command_stops_the_rest() {
    let tree = TempTree::with_files(
        "deps-update-fail",
        &[("requirements.txt", "requests==2.28.0\n")],
    );
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![outcome(Some(1), "", "")]);
    let error = service
        .update(
            tree.path(),
            "pip:requirements.txt",
            &[UpdateTarget {
                name: "requests".into(),
                version: "2.32.3".into(),
            }],
            &runner,
            &mut |_| {},
        )
        .expect_err("update fails");
    assert_eq!(error, "Exited with code 1.");
    assert_eq!(runner.commands().len(), 1);
}

#[test]
fn an_empty_update_selection_is_refused() {
    let tree = TempTree::with_files("deps-update-empty", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![]);
    let error = service
        .update(tree.path(), "npm:package.json", &[], &runner, &mut |_| {})
        .expect_err("nothing chosen");
    assert_eq!(error, "Choose at least one package.");
}

#[test]
fn an_invalid_package_name_is_refused_before_any_command() {
    let tree = TempTree::with_files("deps-update-bad", &[("package.json", "{}")]);
    let service = DepsService::new(now);
    let runner = FakeRunner::new(vec![]);
    let error = service
        .update(
            tree.path(),
            "npm:package.json",
            &[UpdateTarget {
                name: "--global".into(),
                version: "1.0.0".into(),
            }],
            &runner,
            &mut |_| {},
        )
        .expect_err("bad name");
    assert_eq!(error, "A package name or version is not valid.");
    assert!(runner.commands().is_empty());
}

fn command(program: &'static str, args: &[&str]) -> DepsCommand {
    DepsCommand {
        program,
        args: args.iter().map(|arg| arg.to_string()).collect(),
    }
}

#[test]
fn checks_get_two_minutes_and_dotnet_checks_five() {
    assert_eq!(
        timeout_for(&command("npm", &["outdated", "--json"])),
        CHECK_TIMEOUT
    );
    assert_eq!(CHECK_TIMEOUT, Duration::from_secs(120));
    assert_eq!(
        timeout_for(&command("pip", &["list", "--outdated", "--format=json"])),
        CHECK_TIMEOUT
    );
    assert_eq!(
        timeout_for(&command("dotnet", &["list", "package", "--outdated"])),
        DOTNET_CHECK_TIMEOUT
    );
    assert_eq!(DOTNET_CHECK_TIMEOUT, Duration::from_secs(300));
}

#[test]
fn updates_get_fifteen_minutes_whatever_the_program() {
    assert_eq!(
        timeout_for(&command("npm", &["install", "left-pad@1.3.0"])),
        UPDATE_TIMEOUT
    );
    assert_eq!(
        timeout_for(&command("dotnet", &["add", "package", "Serilog"])),
        UPDATE_TIMEOUT
    );
    assert_eq!(timeout_for(&command("npm", &[])), Duration::from_secs(900));
}
