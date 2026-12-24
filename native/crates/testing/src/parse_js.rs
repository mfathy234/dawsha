//! Reads the JSON that vitest and jest write: their report of results, and their list of tests.

use crate::model::{TestCase, TestFramework, TestOutcome, TestResult};
use crate::parse_common::{expected_actual, merge_results, to_project_relative, with_detail};
use serde_json::Value;

fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn titles(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn ms_of(value: &Value) -> u64 {
    value
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .map_or(0, |ms| ms.round() as u64)
}

fn outcome_of(status: &str) -> TestOutcome {
    match status {
        "passed" => TestOutcome::Pass,
        "failed" => TestOutcome::Fail,
        _ => TestOutcome::Skip,
    }
}

/// Reads a vitest or jest JSON report. Bad JSON gives no results.
pub fn parse_jest_json(text: &str, folder: &str) -> Vec<TestResult> {
    let Ok(data) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for file in data
        .get("testResults")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = text_of(file, "name");
        let rel = to_project_relative(&name, folder).unwrap_or(name);
        for test in file
            .get("assertionResults")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let mut parts = titles(test, "ancestorTitles");
            parts.push(text_of(test, "title"));
            let id = format!("{rel}::{}", parts.join(" > "));
            let outcome = outcome_of(&text_of(test, "status"));
            let base = TestResult::new(&id, outcome, ms_of(test));
            if outcome != TestOutcome::Fail {
                results.push(base);
                continue;
            }
            let message = titles(test, "failureMessages").join("\n");
            let first = message.split('\n').next().unwrap_or("").to_owned();
            let detailed = with_detail(base, &first, &message, folder);
            let values = expected_actual(&message);
            results.push(TestResult {
                expected: values.expected,
                actual: values.actual,
                file: detailed.file.clone().or(Some(rel.clone())),
                ..detailed
            });
        }
    }
    merge_results(results)
}

/// Reads `vitest list --json`: one test per row, with its file and the suite chain of its name.
pub fn parse_vitest_list(text: &str, folder: &str) -> Vec<TestCase> {
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut tests = Vec::new();
    for row in &rows {
        let (Some(name), Some(raw_file)) = (
            row.get("name").and_then(Value::as_str),
            row.get("file").and_then(Value::as_str),
        ) else {
            continue;
        };
        let file = to_project_relative(raw_file, folder).unwrap_or_else(|| raw_file.to_owned());
        let parts: Vec<&str> = name.split(" > ").collect();
        let last = parts.last().copied().unwrap_or(name);
        let group = if parts.len() > 1 {
            parts[..parts.len() - 1].join(" > ")
        } else {
            String::new()
        };
        let group = if group.is_empty() {
            file.rsplit('/').next().unwrap_or(&file).to_owned()
        } else {
            group
        };
        tests.push(TestCase {
            file: Some(file.clone()),
            ..TestCase::new(
                &format!("{file}::{name}"),
                TestFramework::Vitest,
                last,
                &group,
            )
        });
    }
    tests
}
