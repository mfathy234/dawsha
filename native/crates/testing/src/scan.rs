//! The instant tier: finds test declarations by their attribute, function or call name, with no build and no process.

use crate::model::TestFramework;
use crate::pattern::{is_match, Pattern};
use regex::Regex;
use std::sync::LazyLock;

/// One test declaration found in a file's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScannedTest {
    pub framework: TestFramework,
    pub name: String,
    pub group: String,
    /// 1-based line of the declaration.
    pub line: u32,
}

const TEXT_LIMIT: usize = 2_000_000;

static CS_ATTR: Pattern = LazyLock::new(|| {
    Regex::new(r"^\s*\[\s*(Fact|Theory|Test|TestCase|TestMethod|DataTestMethod)\b").ok()
});
static CS_CLASS: Pattern =
    LazyLock::new(|| Regex::new(r"\b(?:class|record)\s+([A-Za-z_]\w*)").ok());
static CS_METHOD: Pattern = LazyLock::new(|| {
    Regex::new(r"\b(?:async\s+)?(?:Task|void|ValueTask|[\w<>\[\]]+)\s+([A-Za-z_]\w*)\s*\(").ok()
});
static CS_OPEN_ATTR: Pattern = LazyLock::new(|| Regex::new(r"^\s*\[").ok());
static NEW_WORD: Pattern = LazyLock::new(|| Regex::new(r"\bnew\b").ok());
static CS_NAMESPACE: Pattern = LazyLock::new(|| Regex::new(r"(?m)^\s*namespace\s+([\w.]+)").ok());
static JS_SUITE: Pattern = LazyLock::new(|| {
    Regex::new(r#"^(\s*)(?:describe|suite)(?:\.\w+)*\s*\(\s*(?:'(.+?)'|"(.+?)"|`(.+?)`)"#).ok()
});
static JS_TEST: Pattern = LazyLock::new(|| {
    Regex::new(r#"^(\s*)(?:it|test)(?:\.\w+)*\s*\(\s*(?:'(.+?)'|"(.+?)"|`(.+?)`)"#).ok()
});
static PY_CLASS: Pattern = LazyLock::new(|| Regex::new(r"^class\s+(Test\w*)").ok());
static PY_TEST: Pattern =
    LazyLock::new(|| Regex::new(r"^(\s*)(?:async\s+)?def\s+(test_\w*)\s*\(").ok());
static CS_TEST_ATTR: Pattern =
    LazyLock::new(|| Regex::new(r"\[(Fact|Theory|Test|TestCase|TestMethod|DataTestMethod)\b").ok());

/// The framework a source file's path belongs to, by its extension.
pub fn test_framework_of_path(path: &str) -> Option<TestFramework> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".cs") {
        Some(TestFramework::Dotnet)
    } else if [".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".mts", ".cts"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        Some(TestFramework::Vitest)
    } else if lower.ends_with(".py") {
        Some(TestFramework::Pytest)
    } else {
        None
    }
}

/// Whether a file's text can hold C# test declarations at all.
pub fn has_cs_test_attribute(text: &str) -> bool {
    is_match(&CS_TEST_ATTR, text)
}

/// Finds the test declarations in a file's text. Huge text and unknown file types find nothing.
pub fn scan_tests(text: &str, path: &str) -> Vec<ScannedTest> {
    let Some(framework) = test_framework_of_path(path) else {
        return Vec::new();
    };
    if text.len() > TEXT_LIMIT {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    match framework {
        TestFramework::Dotnet => scan_csharp(&lines),
        TestFramework::Pytest => scan_python(&lines, path),
        TestFramework::Vitest | TestFramework::Jest => scan_script(&lines),
    }
}

fn scan_csharp(lines: &[&str]) -> Vec<ScannedTest> {
    let mut found = Vec::new();
    let mut group = String::new();
    let mut pending = false;
    for (index, line) in lines.iter().enumerate() {
        if let Some(class) = captured(&CS_CLASS, line, 1) {
            if !is_match(&CS_OPEN_ATTR, line) && !is_match(&NEW_WORD, line) {
                group = class;
            }
        }
        if is_match(&CS_ATTR, line) {
            pending = true;
            continue;
        }
        if pending {
            if is_match(&CS_OPEN_ATTR, line) || line.trim().is_empty() {
                continue;
            }
            if let Some(name) = captured(&CS_METHOD, line, 1) {
                found.push(ScannedTest {
                    framework: TestFramework::Dotnet,
                    name,
                    group: group.clone(),
                    line: u32::try_from(index + 1).unwrap_or(u32::MAX),
                });
            }
            pending = false;
        }
    }
    found
}

fn scan_python(lines: &[&str], path: &str) -> Vec<ScannedTest> {
    let mut found = Vec::new();
    let mut group = String::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(class) = captured(&PY_CLASS, line, 1) {
            group = class;
        } else if line.starts_with(|c: char| !c.is_whitespace()) && !line.trim().is_empty() {
            group.clear();
        }
        let Some(test) = PY_TEST.as_ref().and_then(|re| re.captures(line)) else {
            continue;
        };
        let indented = test.get(1).is_some_and(|m| !m.as_str().is_empty());
        if !indented && !group.is_empty() {
            group.clear();
        }
        let name = test
            .get(2)
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default();
        let fallback = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
        found.push(ScannedTest {
            framework: TestFramework::Pytest,
            name,
            group: if group.is_empty() {
                fallback
            } else {
                group.clone()
            },
            line: u32::try_from(index + 1).unwrap_or(u32::MAX),
        });
    }
    found
}

fn scan_script(lines: &[&str]) -> Vec<ScannedTest> {
    let mut found = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(suite) = js_title(&JS_SUITE, line) {
            while stack.last().is_some_and(|(indent, _)| *indent >= suite.0) {
                stack.pop();
            }
            stack.push((suite.0, suite.1));
            continue;
        }
        let Some((indent, title)) = js_title(&JS_TEST, line) else {
            continue;
        };
        while stack.last().is_some_and(|(depth, _)| *depth >= indent) {
            stack.pop();
        }
        let group = stack
            .iter()
            .map(|(_, title)| title.as_str())
            .collect::<Vec<_>>()
            .join(" > ");
        found.push(ScannedTest {
            framework: TestFramework::Vitest,
            name: title,
            group,
            line: u32::try_from(index + 1).unwrap_or(u32::MAX),
        });
    }
    found
}

/// The indentation and title of a describe/it line, or `None`.
fn js_title(pattern: &Pattern, line: &str) -> Option<(usize, String)> {
    let captures = pattern.as_ref()?.captures(line)?;
    let title = (2..=4)
        .find_map(|group| captures.get(group))?
        .as_str()
        .to_owned();
    let indent = captures.get(1).map_or(0, |m| m.as_str().len());
    Some((indent, title))
}

fn captured(pattern: &Pattern, line: &str, group: usize) -> Option<String> {
    let captures = pattern.as_ref()?.captures(line)?;
    captures.get(group).map(|m| m.as_str().to_owned())
}

/// The id the authoritative tier and the results use for a scanned test, so both meet in one row.
pub fn scanned_id(test: &ScannedTest, path: &str, namespace_hint: &str) -> String {
    match test.framework {
        TestFramework::Dotnet => {
            let prefix = if namespace_hint.is_empty() {
                String::new()
            } else {
                format!("{namespace_hint}.")
            };
            format!("{prefix}{}.{}", test.group, test.name)
        }
        TestFramework::Pytest => {
            if test.group.ends_with(".py") {
                format!("{path}::{}", test.name)
            } else {
                format!("{path}::{}::{}", test.group, test.name)
            }
        }
        TestFramework::Vitest | TestFramework::Jest => {
            let prefix = if test.group.is_empty() {
                String::new()
            } else {
                format!("{} > ", test.group)
            };
            format!("{path}::{prefix}{}", test.name)
        }
    }
}

/// The namespace a C# file declares, or an empty text.
pub fn csharp_namespace(text: &str) -> String {
    captured(&CS_NAMESPACE, text, 1).unwrap_or_default()
}
