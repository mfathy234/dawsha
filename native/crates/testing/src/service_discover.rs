//! Discovery: asks each framework for its tests (or reads them from the source when the runner cannot list them) and locates them in the files.

use crate::detect::Detection;
use crate::exec::{CancelToken, CommandSpec, ExecOptions};
use crate::model::{Discovery, TestCase, TestFramework};
use crate::parse_dotnet::parse_dotnet_list;
use crate::parse_js::parse_vitest_list;
use crate::parse_python::parse_pytest_collect;
use crate::plan::{node_bin, plan_run, PlanInput};
use crate::safety::normalize_folder;
use crate::scan::{has_cs_test_attribute, scan_tests, scanned_id, ScannedTest};
use crate::service::{error_text, first_text, lock, Core, DISCOVER_TIMEOUT, MAX_TESTS, STOPPED};
use std::collections::HashMap;
use std::path::Path;

const LOCATE_FILES: usize = 3000;
const LOCATE_MAX_BYTES: u64 = 1_000_000;
const JEST_FILES: usize = 2000;

/// Where a dotnet test's declaration is, as the source names it.
struct Location {
    file: String,
    line: u32,
}

/// The project file of a csproj: its folder (empty at the root) and its name without the extension.
struct Project {
    dir: String,
    name: String,
}

fn project_of(path: &str) -> Project {
    let (dir, file) = match path.rfind('/') {
        Some(at) => (path[..at].to_owned(), &path[at + 1..]),
        None => (String::new(), path),
    };
    let name = if file.to_ascii_lowercase().ends_with(".csproj") {
        &file[..file.len() - ".csproj".len()]
    } else {
        file
    }
    .to_owned();
    Project { dir, name }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Core {
    /// Runs discovery for every framework of a folder and stores what it found under the folder's key.
    pub(crate) fn discover_in(
        &self,
        folder: &str,
        cancel: &CancelToken,
    ) -> Result<Discovery, String> {
        let root = Path::new(folder);
        let detection = self.detect(folder);
        let key = normalize_folder(folder);
        if detection.frameworks.is_empty() {
            lock(&self.state).discovered.insert(key, HashMap::new());
            return Ok(Discovery {
                tests: Vec::new(),
                frameworks: Vec::new(),
                truncated: false,
            });
        }
        let mut tests = Vec::new();
        let mut notes = Vec::new();
        for framework in &detection.frameworks {
            if cancel.is_cancelled() {
                return Err(STOPPED.to_owned());
            }
            match self.discover_one(root, *framework, &detection, cancel) {
                Ok(found) => tests.extend(found),
                Err(note) => notes.push(note),
            }
        }
        if cancel.is_cancelled() {
            return Err(STOPPED.to_owned());
        }
        if tests.is_empty() && !notes.is_empty() {
            return Err(notes.join("\n"));
        }
        let truncated = tests.len() > MAX_TESTS || detection.truncated;
        tests.truncate(MAX_TESTS);
        let map = tests
            .iter()
            .map(|test| (test.id.clone(), test.clone()))
            .collect();
        lock(&self.state).discovered.insert(key, map);
        Ok(Discovery {
            tests,
            frameworks: detection.frameworks,
            truncated,
        })
    }

    fn discover_one(
        &self,
        root: &Path,
        framework: TestFramework,
        detection: &Detection,
        cancel: &CancelToken,
    ) -> Result<Vec<TestCase>, String> {
        let options = ExecOptions {
            cancel: cancel.clone(),
            timeout: DISCOVER_TIMEOUT,
        };
        match framework {
            TestFramework::Dotnet => self.discover_dotnet(root, detection, &options),
            TestFramework::Pytest => self.discover_pytest(root, &options),
            TestFramework::Vitest | TestFramework::Jest => {
                self.discover_script(root, framework, &options)
            }
        }
    }

    fn discover_pytest(&self, root: &Path, options: &ExecOptions) -> Result<Vec<TestCase>, String> {
        let command = CommandSpec {
            program: (self.python)(),
            args: [
                "-m",
                "pytest",
                "--collect-only",
                "-q",
                "-p",
                "no:cacheprovider",
            ]
            .map(str::to_owned)
            .to_vec(),
            env: vec![("PYTHONUNBUFFERED".to_owned(), "1".to_owned())],
            cwd: root.to_path_buf(),
        };
        let run = self.exec.run(&command, options);
        if let Some(error) = run.error {
            return Err(error);
        }
        let tests = parse_pytest_collect(&run.stdout);
        if !tests.is_empty() || run.code == Some(0) {
            return Ok(tests);
        }
        Err(format!(
            "pytest found no tests.\n{}",
            error_text(first_text(&run.stderr, &run.stdout))
        ))
    }

    fn discover_dotnet(
        &self,
        root: &Path,
        detection: &Detection,
        options: &ExecOptions,
    ) -> Result<Vec<TestCase>, String> {
        let folder = root.to_string_lossy().into_owned();
        let lane = self.lane.acquire(&folder);
        let mut listed = Vec::new();
        for target in &detection.dotnet_targets {
            let plan = plan_run(&PlanInput {
                folder: root,
                framework: TestFramework::Dotnet,
                tests: &[],
                whole_files: &[],
                all: true,
                coverage: false,
                data_dir: &self.data_dir(&folder),
                node: &self.node,
                python: None,
                dotnet_target: Some(target),
            });
            let mut command = plan.command;
            let cut = command
                .args
                .iter()
                .position(|arg| arg == "--results-directory")
                .unwrap_or(command.args.len());
            command.args.truncate(cut);
            command.args.push("--list-tests".to_owned());
            let run = self.exec.run(&command, options);
            if let Some(error) = run.error {
                return Err(error);
            }
            let found = parse_dotnet_list(&run.stdout);
            if found.is_empty() && run.code.is_some_and(|code| code != 0) {
                return Err(format!(
                    "dotnet test could not list tests.\n{}",
                    error_text(first_text(&run.stdout, &run.stderr))
                ));
            }
            listed.extend(found);
        }
        drop(lane);
        Ok(self.locate_dotnet(root, detection, listed))
    }

    /// Finds the declaration of each listed dotnet test in the source, and the project it belongs to.
    fn locate_dotnet(
        &self,
        root: &Path,
        detection: &Detection,
        listed: Vec<TestCase>,
    ) -> Vec<TestCase> {
        let mut index: HashMap<String, Location> = HashMap::new();
        for file in detection.cs_files.iter().take(LOCATE_FILES) {
            let path = root.join(file);
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.len() > LOCATE_MAX_BYTES {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if !has_cs_test_attribute(&text) {
                continue;
            }
            for test in scan_tests(&text, file) {
                index.insert(
                    format!("{}.{}", test.group, test.name),
                    Location {
                        file: file.clone(),
                        line: test.line,
                    },
                );
            }
        }
        let projects: Vec<Project> = detection
            .csprojs
            .iter()
            .map(|path| project_of(path))
            .collect();
        listed
            .into_iter()
            .map(|test| locate_one(test, &index, &projects))
            .collect()
    }

    fn discover_script(
        &self,
        root: &Path,
        framework: TestFramework,
        options: &ExecOptions,
    ) -> Result<Vec<TestCase>, String> {
        let env = vec![
            ("CI".to_owned(), "1".to_owned()),
            ("FORCE_COLOR".to_owned(), "0".to_owned()),
        ];
        if framework == TestFramework::Vitest {
            let command = CommandSpec {
                program: self.node.clone(),
                args: vec![
                    node_bin(root, &["vitest", "vitest.mjs"])
                        .to_string_lossy()
                        .into_owned(),
                    "list".to_owned(),
                    "--json".to_owned(),
                ],
                env,
                cwd: root.to_path_buf(),
            };
            let run = self.exec.run(&command, options);
            if let Some(error) = run.error {
                return Err(error);
            }
            let tests = run
                .stdout
                .find('[')
                .map(|at| parse_vitest_list(&run.stdout[at..], &root.to_string_lossy()))
                .unwrap_or_default();
            if !tests.is_empty() {
                return Ok(tests);
            }
            if run.code.is_some_and(|code| code != 0) {
                return Err(format!(
                    "vitest could not list tests.\n{}",
                    error_text(first_text(&run.stderr, &run.stdout))
                ));
            }
            return Ok(tests);
        }
        let command = CommandSpec {
            program: self.node.clone(),
            args: vec![
                node_bin(root, &["jest", "bin", "jest.js"])
                    .to_string_lossy()
                    .into_owned(),
                "--listTests".to_owned(),
                "--json".to_owned(),
            ],
            env,
            cwd: root.to_path_buf(),
        };
        let run = self.exec.run(&command, options);
        if let Some(error) = run.error {
            return Err(error);
        }
        let files = run
            .stdout
            .find('[')
            .and_then(|at| serde_json::from_str::<Vec<serde_json::Value>>(&run.stdout[at..]).ok())
            .ok_or_else(|| "jest listed no test files.".to_owned())?;
        let folder_slash = root.to_string_lossy().replace('\\', "/");
        let prefix = format!("{folder_slash}/");
        let mut tests = Vec::new();
        for abs in files
            .iter()
            .filter_map(|value| value.as_str())
            .take(JEST_FILES)
        {
            let rel = abs.replace('\\', "/").replacen(&prefix, "", 1);
            let text = std::fs::read_to_string(abs).unwrap_or_default();
            for found in scan_tests(&text, &rel) {
                tests.push(jest_case(&found, &rel));
            }
        }
        Ok(tests)
    }
}

fn locate_one(test: TestCase, index: &HashMap<String, Location>, projects: &[Project]) -> TestCase {
    let parts: Vec<&str> = test.id.split('.').collect();
    let key = parts[parts.len().saturating_sub(2)..].join(".");
    let Some(hit) = index.get(&key) else {
        return test;
    };
    let project = projects
        .iter()
        .filter(|project| hit.file.starts_with(&format!("{}/", project.dir)))
        .fold(None, |best: Option<&Project>, candidate| match best {
            Some(known) if known.dir.len() >= candidate.dir.len() => Some(known),
            _ => Some(candidate),
        });
    let group = if parts.len() > 1 {
        parts[parts.len() - 2].to_owned()
    } else {
        test.group.clone()
    };
    TestCase {
        group,
        file: Some(hit.file.clone()),
        line: Some(hit.line),
        project: project.map(|project| project.name.clone()),
        ..test
    }
}

fn jest_case(found: &ScannedTest, rel: &str) -> TestCase {
    let group = if found.group.is_empty() {
        basename(rel).to_owned()
    } else {
        found.group.clone()
    };
    TestCase {
        file: Some(rel.to_owned()),
        line: Some(found.line),
        ..TestCase::new(
            &scanned_id(found, rel, ""),
            TestFramework::Jest,
            &found.name,
            &group,
        )
    }
}
