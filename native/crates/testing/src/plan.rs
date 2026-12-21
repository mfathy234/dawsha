//! Builds the command that runs a set of tests, and says where its report and coverage will be written.

use crate::exec::CommandSpec;
use crate::model::{TestCase, TestFramework};
use crate::safety::is_safe_test_file;
use std::path::{Path, PathBuf};

/// What a run should cover and where its files go.
#[derive(Clone, Debug)]
pub struct PlanInput<'a> {
    pub folder: &'a Path,
    pub framework: TestFramework,
    pub tests: &'a [TestCase],
    pub whole_files: &'a [String],
    pub all: bool,
    pub coverage: bool,
    /// A private folder for this project's reports, coverage and build output.
    pub data_dir: &'a Path,
    pub node: &'a str,
    pub python: Option<&'a str>,
    pub dotnet_target: Option<&'a str>,
}

/// The format of the report a run writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    Trx,
    Jest,
    Junit,
}

/// Where a run's report is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportSpec {
    pub kind: ReportKind,
    pub path: PathBuf,
}

/// The format of the coverage a run writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverageKind {
    Cobertura,
    Lcov,
}

/// Where a run's coverage is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageSpec {
    pub kind: CoverageKind,
    pub dir: PathBuf,
}

/// One planned command with the files it will leave behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedRun {
    pub framework: TestFramework,
    pub command: CommandSpec,
    pub report: ReportSpec,
    pub coverage: Option<CoverageSpec>,
}

/// A test name the dotnet filter can take: word characters and a few separators, with any parameter list cut off.
fn safe_dotnet_name(id: &str) -> bool {
    let head = match id.find('(') {
        Some(at) => &id[..at],
        None => id,
    };
    !head.is_empty()
        && head.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '.' | '+' | '`' | '<' | '>' | ',' | '-' | ' ')
        })
}

fn escape_regex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\.*+?^${}()|[]".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The node_modules binary path inside a project.
pub fn node_bin(folder: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(folder.join("node_modules"), |path, part| path.join(part))
}

/// Plans the command for one framework's share of a run.
pub fn plan_run(input: &PlanInput<'_>) -> PlannedRun {
    match input.framework {
        TestFramework::Dotnet => plan_dotnet(input),
        TestFramework::Pytest => plan_pytest(input),
        TestFramework::Vitest | TestFramework::Jest => plan_script(input),
    }
}

fn plan_dotnet(input: &PlanInput<'_>) -> PlannedRun {
    let results = input.data_dir.join("results");
    let mut args: Vec<String> = vec!["test".to_owned()];
    if let Some(target) = input.dotnet_target {
        args.push(target.to_owned());
    }
    args.extend(
        [
            "--artifacts-path",
            &text(&input.data_dir.join("artifacts")),
            "--results-directory",
            &text(&results),
            "--logger",
            "trx;LogFilePrefix=run",
            "--nologo",
        ]
        .map(str::to_owned),
    );
    let ids: Vec<&str> = input
        .tests
        .iter()
        .map(|test| test.id.as_str())
        .filter(|id| safe_dotnet_name(id))
        .collect();
    if !input.all && !ids.is_empty() {
        let filter = ids
            .iter()
            .map(|id| format!("FullyQualifiedName~{id}"))
            .collect::<Vec<_>>()
            .join("|");
        args.extend(["--filter".to_owned(), filter]);
    }
    if input.coverage {
        args.extend(["--collect".to_owned(), "XPlat Code Coverage".to_owned()]);
    }
    PlannedRun {
        framework: TestFramework::Dotnet,
        command: CommandSpec {
            program: "dotnet".to_owned(),
            args,
            env: vec![
                ("DOTNET_CLI_UI_LANGUAGE".to_owned(), "en".to_owned()),
                ("DOTNET_NOLOGO".to_owned(), "1".to_owned()),
            ],
            cwd: input.folder.to_path_buf(),
        },
        report: ReportSpec {
            kind: ReportKind::Trx,
            path: results.join("run.trx"),
        },
        coverage: input.coverage.then_some(CoverageSpec {
            kind: CoverageKind::Cobertura,
            dir: results,
        }),
    }
}

fn plan_pytest(input: &PlanInput<'_>) -> PlannedRun {
    let report = input.data_dir.join("pytest.xml");
    let mut args: Vec<String> = vec![
        "-m".to_owned(),
        "pytest".to_owned(),
        "-q".to_owned(),
        format!("--junitxml={}", text(&report)),
        "-p".to_owned(),
        "no:cacheprovider".to_owned(),
    ];
    if !input.all {
        let ids: Vec<String> = input
            .tests
            .iter()
            .filter(|test| is_safe_test_file(test.id.split("::").next().unwrap_or("")))
            .map(|test| test.id.clone())
            .collect();
        if !ids.is_empty() {
            args.push("--".to_owned());
            args.extend(ids);
        }
    }
    PlannedRun {
        framework: TestFramework::Pytest,
        command: CommandSpec {
            program: input.python.unwrap_or("python").to_owned(),
            args,
            env: vec![("PYTHONUNBUFFERED".to_owned(), "1".to_owned())],
            cwd: input.folder.to_path_buf(),
        },
        report: ReportSpec {
            kind: ReportKind::Junit,
            path: report,
        },
        coverage: None,
    }
}

fn plan_script(input: &PlanInput<'_>) -> PlannedRun {
    let jest = input.framework == TestFramework::Jest;
    let report = input.data_dir.join("script.json");
    let bin = if jest {
        node_bin(input.folder, &["jest", "bin", "jest.js"])
    } else {
        node_bin(input.folder, &["vitest", "vitest.mjs"])
    };
    let covdir = input.data_dir.join("coverage");
    let mut args: Vec<String> = vec![text(&bin)];
    if jest {
        args.extend([
            "--json".to_owned(),
            format!("--outputFile={}", text(&report)),
            "--colors=false".to_owned(),
        ]);
    } else {
        args.extend([
            "run".to_owned(),
            "--reporter=json".to_owned(),
            format!("--outputFile={}", text(&report)),
            "--color=false".to_owned(),
        ]);
    }
    if !input.all {
        add_script_filter(input, &mut args);
    }
    if input.coverage {
        if jest {
            args.extend([
                "--coverage".to_owned(),
                "--coverageReporters=lcov".to_owned(),
                format!("--coverageDirectory={}", text(&covdir)),
            ]);
        } else {
            args.extend([
                "--coverage.enabled".to_owned(),
                "--coverage.reporter=lcov".to_owned(),
                format!("--coverage.reportsDirectory={}", text(&covdir)),
            ]);
        }
    }
    PlannedRun {
        framework: input.framework,
        command: CommandSpec {
            program: input.node.to_owned(),
            args,
            env: vec![
                ("CI".to_owned(), "1".to_owned()),
                ("FORCE_COLOR".to_owned(), "0".to_owned()),
            ],
            cwd: input.folder.to_path_buf(),
        },
        report: ReportSpec {
            kind: ReportKind::Jest,
            path: report,
        },
        coverage: input.coverage.then_some(CoverageSpec {
            kind: CoverageKind::Lcov,
            dir: covdir,
        }),
    }
}

/// Takes the selected files, and a name filter when any of them is only partly selected.
fn add_script_filter(input: &PlanInput<'_>, args: &mut Vec<String>) {
    let mut files: Vec<&str> = Vec::new();
    for file in input.tests.iter().filter_map(|test| test.file.as_deref()) {
        if is_safe_test_file(file) && !files.contains(&file) {
            files.push(file);
        }
    }
    args.extend(files.iter().map(|file| (*file).to_owned()));
    let partial = files
        .iter()
        .any(|file| !input.whole_files.iter().any(|whole| whole == file));
    if partial && !input.tests.is_empty() {
        let names: Vec<String> = input
            .tests
            .iter()
            .map(|test| escape_regex(&test.name))
            .collect();
        args.extend(["-t".to_owned(), names.join("|")]);
    }
}

/// The frameworks a selection of tests uses, each once, in first-seen order.
pub fn frameworks_of(tests: &[TestCase]) -> Vec<TestFramework> {
    let mut found: Vec<TestFramework> = Vec::new();
    for test in tests {
        if !found.contains(&test.framework) {
            found.push(test.framework);
        }
    }
    found
}
