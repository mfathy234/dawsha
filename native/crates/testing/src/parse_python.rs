//! Reads pytest: the node ids `--collect-only` prints, and the JUnit report a run writes, matched back to those ids.

use crate::model::{TestCase, TestFramework, TestOutcome, TestResult};
use crate::parse_common::{merge_results, with_detail, xml_attrs, xml_text};
use regex::Regex;
use std::collections::HashSet;

fn cut_bracket(text: &str) -> &str {
    match text.find('[') {
        Some(at) => &text[..at],
        None => text,
    }
}

/// The node ids pytest collected, one per line, without their parameters and without repeats.
pub fn parse_pytest_collect(text: &str) -> Vec<TestCase> {
    let mut tests = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let id = line.trim();
        if !id.contains("::") {
            continue;
        }
        let mut parts = id.split("::");
        let file = parts.next().unwrap_or("");
        if file.chars().any(char::is_whitespace) {
            continue;
        }
        let rest: Vec<&str> = parts.collect();
        let name = cut_bracket(rest.last().copied().unwrap_or(""));
        let id = cut_bracket(id).to_owned();
        if !seen.insert(id.clone()) {
            continue;
        }
        let group = if rest.len() > 1 {
            rest[..rest.len() - 1].join("::")
        } else {
            file.rsplit('/').next().unwrap_or(file).to_owned()
        };
        tests.push(TestCase {
            file: Some(file.to_owned()),
            ..TestCase::new(&id, TestFramework::Pytest, name, &group)
        });
    }
    tests
}

/// Reads a JUnit report, mapping each case to a known node id where one matches.
pub fn parse_junit(xml: &str, known: &[String], folder: &str) -> Vec<TestResult> {
    let Ok(case_re) = Regex::new(r"(?s)<testcase\b([^>]*?)(?:/>|>(.*?)</testcase>)") else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for captures in case_re.captures_iter(xml) {
        let attrs = xml_attrs(captures.get(1).map_or("", |m| m.as_str()));
        let body = captures.get(2).map_or("", |m| m.as_str());
        let name = cut_bracket(attrs.get("name").map_or("", String::as_str));
        let classname = attrs.get("classname").map_or("", String::as_str);
        let id = match_pytest_id(known, classname, name);
        let ms = attrs
            .get("time")
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .map_or(0, |seconds| (seconds * 1000.0).round() as u64);
        if body.contains("<skipped") {
            results.push(TestResult::new(&id, TestOutcome::Skip, ms));
            continue;
        }
        match failure_of(body) {
            None => results.push(TestResult::new(&id, TestOutcome::Pass, ms)),
            Some((failure_attrs, failure_text)) => {
                let message = xml_attrs(failure_attrs)
                    .get("message")
                    .cloned()
                    .unwrap_or_default();
                let stack = xml_text(failure_text).trim().to_owned();
                let headline = if message.is_empty() {
                    stack.split('\n').next().unwrap_or("").to_owned()
                } else {
                    message.clone()
                };
                results.push(with_detail(
                    TestResult::new(&id, TestOutcome::Fail, ms),
                    &headline,
                    &stack,
                    folder,
                ));
            }
        }
    }
    merge_results(results)
}

/// The first failure or error element in a test case: its attributes and text.
fn failure_of(body: &str) -> Option<(&str, &str)> {
    let found = ["failure", "error"]
        .iter()
        .filter_map(|tag| {
            let pattern =
                Regex::new(&format!(r"(?s)<{tag}\b([^>]*?)(?:/>|>(.*?)</{tag}>)")).ok()?;
            let captures = pattern.captures(body)?;
            let start = captures.get(0)?.start();
            Some((
                start,
                captures.get(1).map_or("", |m| m.as_str()),
                captures.get(2).map_or("", |m| m.as_str()),
            ))
        })
        .min_by_key(|(start, _, _)| *start)?;
    Some((found.1, found.2))
}

/// The node id a JUnit case stands for: the known id that ends with the module path, or one rebuilt from the names.
pub fn match_pytest_id(known: &[String], classname: &str, name: &str) -> String {
    let module: Vec<&str> = classname.split('.').collect();
    for cut in (1..=module.len()).rev() {
        let file = format!("{}.py", module[..cut].join("/"));
        let mut parts = vec![file];
        parts.extend(module[cut..].iter().map(|part| (*part).to_owned()));
        parts.push(name.to_owned());
        let id = parts.join("::");
        let suffix = format!("/{id}");
        if let Some(hit) = known
            .iter()
            .find(|candidate| **candidate == id || candidate.ends_with(&suffix))
        {
            return hit.clone();
        }
    }
    let cut = module
        .iter()
        .position(|part| part.starts_with(|c: char| c.is_ascii_uppercase()));
    let file_parts = match cut {
        Some(at) => &module[..at],
        None => &module[..],
    };
    let mut parts = vec![format!("{}.py", file_parts.join("/"))];
    if let Some(at) = cut {
        parts.extend(module[at..].iter().map(|part| (*part).to_owned()));
    }
    parts.push(name.to_owned());
    parts.join("::")
}
