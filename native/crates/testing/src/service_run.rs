//! Runs: plans each framework's command, runs it, reads its report, publishes the results and reads the coverage.

use crate::coverage::{merge_coverage, parse_cobertura, parse_lcov, CoverageMap};
use crate::detect::Detection;
use crate::exec::{CancelToken, ExecOptions};
use crate::model::{
    RunDone, TestCase, TestEvent, TestFramework, TestOutcome, TestResult, TestRunRequest, TestScope,
};

use crate::parse_js::parse_jest_json;
use crate::parse_python::parse_junit;
use crate::parse_trx::parse_trx;
use crate::plan::{frameworks_of, plan_run, CoverageKind, PlanInput, PlannedRun, ReportKind};
use crate::service::CoverageEntry;
use crate::service::{error_text, first_text, now_ms, Core, BATCH, MAX_TESTS, RUN_TIMEOUT};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const FIND_DEPTH: usize = 4;

impl Core {
    /// Runs the request end to end and reports `done` once. A failure of one command does not stop the others.
    pub(crate) fn execute(&self, request: &TestRunRequest, cancel: &CancelToken) {
        let data_dir = self.data_dir(&request.folder);
        let all = request.scope == TestScope::All;
        let detection = self.detect(&request.folder);
        let python = (self.python)();
        let frameworks = if all {
            detection.frameworks.clone()
        } else {
            frameworks_of(&request.tests)
        };
        let mut failure = String::new();
        if frameworks.is_empty() {
            failure = "No tests were found in this project.".to_owned();
        }
        for framework in frameworks {
            if cancel.is_cancelled() {
                break;
            }
            let plans = self.plans_for(request, framework, &detection, &data_dir, all, &python);
            for plan in plans {
                if let Err(message) = self.run_plan(request, &plan, cancel) {
                    if failure.is_empty() {
                        failure = message;
                    }
                }
            }
        }
        let cancelled = cancel.is_cancelled();
        let done = RunDone {
            ok: failure.is_empty() && !cancelled,
            cancelled,
            error: (!failure.is_empty()).then_some(failure),
            coverage: request.coverage,
        };
        (self.emit)(TestEvent {
            run_id: request.run_id.clone(),
            done: Some(done),
            ..TestEvent::default()
        });
    }

    /// One command for each framework, or one per dotnet test project the selection touches.
    fn plans_for(
        &self,
        request: &TestRunRequest,
        framework: TestFramework,
        detection: &Detection,
        data_dir: &Path,
        all: bool,
        python: &str,
    ) -> Vec<PlannedRun> {
        let tests: Vec<TestCase> = request
            .tests
            .iter()
            .filter(|test| test.framework == framework)
            .cloned()
            .collect();
        let base = PlanInput {
            folder: Path::new(&request.folder),
            framework,
            tests: &tests,
            whole_files: &request.whole_files,
            all,
            coverage: request.coverage,
            data_dir,
            node: &self.node,
            python: Some(python),
            dotnet_target: None,
        };
        if framework != TestFramework::Dotnet {
            return vec![plan_run(&base)];
        }
        let projects: HashSet<&str> = tests
            .iter()
            .filter_map(|test| test.project.as_deref())
            .collect();
        let picked: Vec<&String> = if all || projects.is_empty() {
            Vec::new()
        } else {
            detection
                .dotnet_targets
                .iter()
                .filter(|target| {
                    target.ends_with(".sln")
                        || target.ends_with(".slnx")
                        || projects.contains(project_name(target))
                })
                .collect()
        };
        let targets: Vec<&String> = if picked.is_empty() {
            detection.dotnet_targets.iter().collect()
        } else {
            picked
        };
        let mut plans = Vec::new();
        for (index, target) in targets.iter().enumerate() {
            let project_dir = data_dir.join(format!("p{index}"));
            plans.push(plan_run(&PlanInput {
                dotnet_target: Some(target.as_str()),
                data_dir: &project_dir,
                ..base.clone()
            }));
        }
        plans
    }

    /// Runs one planned command and reads its report. `Err` carries the sentence the person should see.
    fn run_plan(
        &self,
        request: &TestRunRequest,
        plan: &PlannedRun,
        cancel: &CancelToken,
    ) -> Result<(), String> {
        clear_outputs(plan);
        let _ = fs::create_dir_all(plan.report.path.parent().unwrap_or(Path::new(".")));
        let note = if plan.framework == TestFramework::Dotnet {
            "Building the tests"
        } else {
            "Running the tests"
        };
        (self.emit)(TestEvent {
            run_id: request.run_id.clone(),
            note: Some(note.to_owned()),
            ..TestEvent::default()
        });
        let lane =
            (plan.framework == TestFramework::Dotnet).then(|| self.lane.acquire(&request.folder));
        let options = ExecOptions {
            cancel: cancel.clone(),
            timeout: RUN_TIMEOUT,
        };
        let result = self.exec.run(&plan.command, &options);
        drop(lane);
        if result.cancelled {
            return Ok(());
        }
        if let Some(error) = result.error {
            return Err(error);
        }
        let texts = read_report_texts(plan);
        if texts.is_empty() {
            let detail = error_text(first_text(&result.stderr, &result.stdout));
            return Err(format!(
                "The {} run produced no report.\n{detail}",
                plan.framework.as_str()
            ));
        }
        let known: Vec<String> = request.tests.iter().map(|test| test.id.clone()).collect();
        let parsed: Vec<TestResult> = texts
            .iter()
            .flat_map(|text| match plan.report.kind {
                ReportKind::Trx => parse_trx(text, &request.folder),
                ReportKind::Junit => parse_junit(text, &known, &request.folder),
                ReportKind::Jest => parse_jest_json(text, &request.folder),
            })
            .collect();
        let results = merge_service(parsed);
        self.publish(request, plan.framework, &results);
        if plan.coverage.is_some() {
            self.read_coverage(&request.folder, plan);
        }
        let code = result.code.filter(|code| *code != 0);
        let failing = results.iter().any(|test| test.outcome == TestOutcome::Fail);
        if let (ReportKind::Trx, Some(code), false) = (plan.report.kind, code, failing) {
            let detail = error_text(first_text(&result.stderr, &result.stdout));
            return Err(format!(
                "dotnet test exited with code {code} but its reports list no failing test, so some test projects may not have run.\n{detail}"
            ));
        }
        Ok(())
    }

    /// Reports the found tests the tree did not know, then the results in batches.
    fn publish(&self, request: &TestRunRequest, framework: TestFramework, results: &[TestResult]) {
        let known: HashSet<&str> = request.tests.iter().map(|test| test.id.as_str()).collect();
        let found: Vec<TestCase> = results
            .iter()
            .filter(|result| !known.contains(result.id.as_str()))
            .map(|result| case_from_id(framework, result))
            .collect();
        if !found.is_empty() {
            self.remember(&request.folder, &found);
            (self.emit)(TestEvent {
                run_id: request.run_id.clone(),
                found: Some(found.iter().take(MAX_TESTS).cloned().collect()),
                ..TestEvent::default()
            });
        }
        for batch in results.chunks(BATCH) {
            (self.emit)(TestEvent {
                run_id: request.run_id.clone(),
                results: Some(batch.to_vec()),
                ..TestEvent::default()
            });
        }
    }

    /// Reads the coverage a run wrote and merges it into what the folder had before.
    fn read_coverage(&self, folder: &str, plan: &PlannedRun) {
        let Some(spec) = &plan.coverage else {
            return;
        };
        let wanted = match spec.kind {
            CoverageKind::Cobertura => "coverage.cobertura.xml",
            CoverageKind::Lcov => "lcov.info",
        };
        let mut merged = CoverageMap::new();
        for file in find_files(&spec.dir, wanted, 0) {
            let text = fs::read_to_string(&file).unwrap_or_default();
            let parsed = match spec.kind {
                CoverageKind::Cobertura => parse_cobertura(&text),
                CoverageKind::Lcov => parse_lcov(&text),
            };
            merge_coverage(&mut merged, &parsed);
        }
        let mut state = crate::service::lock(&self.state);
        let map = match state.coverage.remove(folder) {
            Some(known) => {
                let mut map = known.map;
                merge_coverage(&mut map, &merged);
                map
            }
            None => merged,
        };
        state
            .coverage
            .insert(folder.to_owned(), CoverageEntry { map, at: now_ms() });
    }
}

/// The project name a dotnet target belongs to: its file name without `.csproj`.
fn project_name(target: &str) -> &str {
    let file = target.rsplit('/').next().unwrap_or(target);
    if file.to_ascii_lowercase().ends_with(".csproj") {
        &file[..file.len() - ".csproj".len()]
    } else {
        file
    }
}

/// Removes the previous run's report and coverage so a run never reads stale files.
fn clear_outputs(plan: &PlannedRun) {
    if plan.report.kind == ReportKind::Trx {
        if let Some(dir) = plan.report.path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    } else {
        let _ = fs::remove_file(&plan.report.path);
    }
    if let Some(spec) = &plan.coverage {
        let _ = fs::remove_dir_all(&spec.dir);
    }
}

/// The text of every report the run left: all TRX files in its folder, or the one JSON or JUnit file.
fn read_report_texts(plan: &PlannedRun) -> Vec<String> {
    if plan.report.kind == ReportKind::Trx {
        let Some(dir) = plan.report.path.parent() else {
            return Vec::new();
        };
        return read_trx_files(dir);
    }
    fs::read_to_string(&plan.report.path)
        .ok()
        .filter(|text| !text.is_empty())
        .map(|text| vec![text])
        .unwrap_or_default()
}

fn read_trx_files(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("trx"))
        })
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter(|text| !text.is_empty())
        .collect()
}

/// Keeps one result per id; the worst outcome wins, and the first place of an id is kept.
fn merge_service(results: Vec<TestResult>) -> Vec<TestResult> {
    let mut merged: Vec<TestResult> = Vec::new();
    for next in results {
        match merged.iter().position(|known| known.id == next.id) {
            None => merged.push(next),
            Some(index) => {
                if worst_rank(next.outcome) > worst_rank(merged[index].outcome) {
                    merged[index] = next;
                }
            }
        }
    }
    merged
}

fn worst_rank(outcome: TestOutcome) -> u8 {
    match outcome {
        TestOutcome::Fail => 2,
        TestOutcome::Pass => 1,
        TestOutcome::Skip => 0,
    }
}

/// Rebuilds the test a result names when discovery did not know it.
fn case_from_id(framework: TestFramework, result: &TestResult) -> TestCase {
    let id = result.id.as_str();
    if framework == TestFramework::Dotnet {
        let parts: Vec<&str> = id.split('.').collect();
        let name = parts.last().copied().unwrap_or(id);
        let group = if parts.len() > 1 {
            parts[parts.len() - 2]
        } else {
            ""
        };
        return TestCase::new(id, framework, name, group);
    }
    let pieces: Vec<&str> = id.split("::").collect();
    let file = pieces.first().copied().unwrap_or(id);
    let rest = pieces.get(1).copied().unwrap_or(id);
    let pytest = framework == TestFramework::Pytest;
    let names: Vec<&str> = if pytest {
        pieces.iter().skip(1).copied().collect()
    } else {
        rest.split(" > ").collect()
    };
    let name = names.last().copied().unwrap_or(id);
    let joined = names[..names.len().saturating_sub(1)].join(if pytest { "::" } else { " > " });
    let group = if joined.is_empty() {
        file.rsplit('/').next().unwrap_or(file).to_owned()
    } else {
        joined
    };
    TestCase {
        file: Some(file.to_owned()),
        ..TestCase::new(id, framework, name, &group)
    }
}

/// Files under `dir` (up to a few folders down) whose name is exactly `wanted`.
fn find_files(dir: &Path, wanted: &str, depth: usize) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && entry.file_name().to_string_lossy() == wanted {
            found.push(path);
        } else if kind.is_dir() && depth < FIND_DEPTH {
            found.extend(find_files(&path, wanted, depth + 1));
        }
    }
    found
}
