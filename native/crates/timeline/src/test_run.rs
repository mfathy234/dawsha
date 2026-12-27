//! Recognises test commands and reads pass and fail counts from test runner output.

use regex::Regex;
use std::sync::LazyLock;

/// Pass and fail counts from a test run. A count is None when the runner did not print it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TestCounts {
    pub passed: Option<u64>,
    pub failed: Option<u64>,
}

const TEST_COMMAND: &str = r"(?i)(?:^|[\s;&|(])(?:(?:npm|pnpm|yarn|bun)\s+(?:run\s+)?test(?::[\w-]+)?|(?:(?:npx|bunx)\s+|pnpm\s+(?:exec\s+)?|yarn\s+)?(?:vitest|jest|mocha|playwright\s+test)|(?:python3?\s+-m\s+)?pytest|py\.test|go\s+test|cargo\s+test|dotnet\s+test)(?:$|[\s;&|)])";
const ANSI: &str = r"\x1b\[[0-9;?]*[ -/]*[@-~]";

/// A fixed pattern, compiled on its first use and kept: a long log has hundreds of commands to look at, and
/// compiling costs far more than matching. An invalid one matches nothing instead of panicking.
macro_rules! pattern {
    ($source:expr) => {{
        static RE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($source).ok());
        RE.as_ref()
    }};
}

/// Whether a shell command runs a test suite (npm test, vitest, pytest, cargo test, and similar).
pub fn is_test_command(command: &str) -> bool {
    pattern!(TEST_COMMAND).is_some_and(|re| re.is_match(command))
}

fn count(text: &str, re: Option<&Regex>) -> u64 {
    re.map_or(0, |re| {
        u64::try_from(re.find_iter(text).count()).unwrap_or(u64::MAX)
    })
}

fn sum_captures(text: &str, re: Option<&Regex>) -> Option<u64> {
    let re = re?;
    let mut total: Option<u64> = None;
    for captures in re.captures_iter(text) {
        let value = captures
            .get(1)
            .and_then(|m| m.as_str().parse::<u64>().ok())
            .unwrap_or(0);
        total = Some(total.unwrap_or(0).saturating_add(value));
    }
    total
}

fn last_capture(text: &str, re: Option<&Regex>) -> Option<u64> {
    let re = re?;
    re.captures_iter(text)
        .filter_map(|captures| captures.get(1)?.as_str().parse::<u64>().ok())
        .last()
}

fn dotnet(text: &str) -> Option<TestCounts> {
    let captures = pattern!(r"Failed:\s*(\d+),\s*Passed:\s*(\d+)")?.captures(text)?;
    Some(TestCounts {
        failed: captures.get(1)?.as_str().parse().ok(),
        passed: captures.get(2)?.as_str().parse().ok(),
    })
}

fn cargo(text: &str) -> Option<TestCounts> {
    let passed = sum_captures(text, pattern!(r"(\d+) passed; \d+ failed"))?;
    let failed = sum_captures(text, pattern!(r"\d+ passed; (\d+) failed"));
    Some(TestCounts {
        passed: Some(passed),
        failed,
    })
}

fn generic(text: &str) -> Option<TestCounts> {
    let summary = pattern!(r"(?i)^\s*Tests?\b")?;
    let lines: Vec<&str> = text
        .split('\n')
        .filter(|line| summary.is_match(line))
        .collect();
    let scope = if lines.is_empty() {
        text.to_string()
    } else {
        lines.join("\n")
    };
    let passed = last_capture(&scope, pattern!(r"(?i)(\d+)\s+(?:passed|passing)"));
    let failed = last_capture(&scope, pattern!(r"(?i)(\d+)\s+(?:failed|failing)"));
    (passed.is_some() || failed.is_some()).then_some(TestCounts { passed, failed })
}

fn go_test(text: &str) -> Option<TestCounts> {
    let failed = match count(text, pattern!(r"(?m)^--- FAIL:")) {
        0 => count(text, pattern!(r"(?m)^FAIL\s")),
        found => found,
    };
    let passed = match count(text, pattern!(r"(?m)^--- PASS:")) {
        0 => count(text, pattern!(r"(?m)^ok\s")),
        found => found,
    };
    (passed + failed > 0).then_some(TestCounts {
        passed: Some(passed),
        failed: Some(failed),
    })
}

/// Pass and fail counts from a test runner's output, or None when the output has no summary.
pub fn parse_test_counts(output: &str) -> Option<TestCounts> {
    let text = match pattern!(ANSI) {
        Some(re) => re.replace_all(output, "").into_owned(),
        None => output.to_string(),
    };
    dotnet(&text)
        .or_else(|| cargo(&text))
        .or_else(|| generic(&text))
        .or_else(|| go_test(&text))
}

/// A short summary such as "23 passed · 1 failed"; a zero failure count is left out.
pub fn test_summary(counts: &TestCounts, ok: Option<bool>) -> String {
    let mut parts = Vec::new();
    if let Some(passed) = counts.passed {
        parts.push(format!("{passed} passed"));
    }
    if let Some(failed) = counts.failed.filter(|failed| *failed > 0) {
        parts.push(format!("{failed} failed"));
    }
    if !parts.is_empty() {
        return parts.join(" · ");
    }
    match ok {
        None => "ran".into(),
        Some(true) => "passed".into(),
        Some(false) => "failed".into(),
    }
}
