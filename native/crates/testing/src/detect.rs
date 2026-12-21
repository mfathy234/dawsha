//! Looks at a project folder and says which test frameworks it uses, without running anything.

use crate::model::TestFramework;
use crate::pattern::{is_match, Pattern};
use regex::Regex;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::LazyLock;

const SKIP: [&str; 14] = [
    "node_modules",
    ".git",
    "bin",
    "obj",
    "dist",
    "out",
    "build",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    "coverage",
    "artifacts",
    ".dawsha",
];
const MAX_ENTRIES: usize = 6000;
const MAX_DEPTH: usize = 6;
const MAX_CSPROJ_READS: usize = 80;

/// Which runner a script project uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptFramework {
    Vitest,
    Jest,
}

/// What a project folder contains for testing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detection {
    pub frameworks: Vec<TestFramework>,
    pub dotnet_targets: Vec<String>,
    pub script_framework: Option<ScriptFramework>,
    /// Project-relative files per language, for locating and scanning tests.
    pub cs_files: Vec<String>,
    pub csprojs: Vec<String>,
    pub py_files: Vec<String>,
    /// The walk stopped at its entry cap, so some files were not seen.
    pub truncated: bool,
}

struct Walk {
    files: Vec<String>,
    truncated: bool,
}

fn walk(root: &Path) -> Walk {
    let mut files = Vec::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(String::new(), 0)]);
    let mut truncated = false;
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(root.join(&dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            if files.len() >= MAX_ENTRIES {
                truncated = true;
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !SKIP.contains(&name.as_str()) && depth < MAX_DEPTH {
                    queue.push_back((rel, depth + 1));
                }
            } else if kind.is_file() {
                files.push(rel);
            }
        }
    }
    Walk { files, truncated }
}

static TEST_SDK: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)Microsoft\.NET\.Test\.Sdk|xunit|nunit|MSTest").ok());
static PY_TEST_NAME: Pattern =
    LazyLock::new(|| Regex::new(r"(?:^|/)(?:test_\w+|\w+_test)\.py$").ok());
static PY_CONFIG: Pattern =
    LazyLock::new(|| Regex::new(r"(?:^|/)(?:pytest\.ini|conftest\.py)$").ok());
static SOLUTION: Pattern = LazyLock::new(|| Regex::new(r"(?i)\.(?:sln|slnx)$").ok());
static CSPROJ: Pattern = LazyLock::new(|| Regex::new(r"(?i)\.csproj$").ok());
static CS_FILE: Pattern = LazyLock::new(|| Regex::new(r"(?i)\.cs$").ok());

fn script_framework(folder: &Path) -> Option<ScriptFramework> {
    let text = std::fs::read_to_string(folder.join("package.json")).ok()?;
    let pkg: serde_json::Value = serde_json::from_str(&text).ok()?;
    let has = |key: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|section| pkg.get(section).and_then(|deps| deps.get(key)).is_some())
    };
    if has("vitest") {
        Some(ScriptFramework::Vitest)
    } else if has("jest") {
        Some(ScriptFramework::Jest)
    } else {
        None
    }
}

/// Detects the test frameworks in a project folder.
pub fn detect_tests(folder: &Path) -> Detection {
    let Walk { files, truncated } = walk(folder);
    let mut csprojs = Vec::new();
    for file in files
        .iter()
        .filter(|f| is_match(&CSPROJ, f))
        .take(MAX_CSPROJ_READS)
    {
        let text = std::fs::read_to_string(folder.join(file)).unwrap_or_default();
        if is_match(&TEST_SDK, &text) {
            csprojs.push(file.clone());
        }
    }
    let solution = files
        .iter()
        .find(|f| !f.contains('/') && is_match(&SOLUTION, f))
        .cloned();
    let dotnet_targets = match (csprojs.is_empty(), solution) {
        (true, _) => Vec::new(),
        (false, Some(solution)) => vec![solution],
        (false, None) => csprojs.clone(),
    };
    let script = script_framework(folder);
    let py_files: Vec<String> = files
        .iter()
        .filter(|f| is_match(&PY_TEST_NAME, f))
        .cloned()
        .collect();
    let pyproject = std::fs::read_to_string(folder.join("pyproject.toml")).unwrap_or_default();
    let py_config = files.iter().any(|f| is_match(&PY_CONFIG, f)) || pyproject.contains("pytest");
    let mut frameworks = Vec::new();
    if !dotnet_targets.is_empty() {
        frameworks.push(TestFramework::Dotnet);
    }
    match script {
        Some(ScriptFramework::Vitest) => frameworks.push(TestFramework::Vitest),
        Some(ScriptFramework::Jest) => frameworks.push(TestFramework::Jest),
        None => {}
    }
    if !py_files.is_empty() || py_config {
        frameworks.push(TestFramework::Pytest);
    }
    let cs_files = files
        .iter()
        .filter(|f| is_match(&CS_FILE, f))
        .cloned()
        .collect();
    Detection {
        frameworks,
        dotnet_targets,
        script_framework: script,
        cs_files,
        csprojs,
        py_files,
        truncated,
    }
}
