//! Reads a dotnet TRX report: each test's outcome, duration and, for failures, the message and stack.

use crate::model::{TestOutcome, TestResult};
use crate::parse_common::{merge_results, with_detail, xml_attrs, xml_child};
use regex::Regex;
use std::collections::HashMap;

fn outcome_of(value: Option<&str>) -> TestOutcome {
    match value {
        Some("Passed") => TestOutcome::Pass,
        Some("NotExecuted") | Some("Inconclusive") | Some("Pending") => TestOutcome::Skip,
        _ => TestOutcome::Fail,
    }
}

/// `hh:mm:ss.fraction` as milliseconds; zero for anything else.
fn clock_ms(duration: Option<&str>) -> u64 {
    let Some(text) = duration else {
        return 0;
    };
    let Ok(pattern) = Regex::new(r"^(\d+):(\d+):(\d+)(?:\.(\d+))?$") else {
        return 0;
    };
    let Some(captures) = pattern.captures(text) else {
        return 0;
    };
    let part = |index: usize| {
        captures
            .get(index)
            .and_then(|m| m.as_str().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let fraction = captures.get(4).map_or("0", |m| m.as_str());
    let fraction_ms = format!("0.{fraction}").parse::<f64>().unwrap_or(0.0) * 1000.0;
    let total = (part(1) * 3600.0 + part(2) * 60.0 + part(3)) * 1000.0 + fraction_ms;
    total.round() as u64
}

fn child_or_empty(body: &str, tag: &str) -> String {
    xml_child(body, tag).unwrap_or_default()
}

/// Reads a TRX file into one result per test, folding repeated rows (a theory's cases) into one.
pub fn parse_trx(xml: &str, folder: &str) -> Vec<TestResult> {
    let methods = test_methods(xml);
    let Ok(results_re) = Regex::new(r"(?s)<UnitTestResult\b([^>]*?)(?:/>|>(.*?)</UnitTestResult>)")
    else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for captures in results_re.captures_iter(xml) {
        let attrs = xml_attrs(captures.get(1).map_or("", |m| m.as_str()));
        let body = captures.get(2).map_or("", |m| m.as_str());
        let name = attrs
            .get("testName")
            .map(|value| cut_parameters(value))
            .unwrap_or_default();
        let id = attrs
            .get("testId")
            .and_then(|key| methods.get(key))
            .cloned()
            .unwrap_or_else(|| name.clone());
        if id.is_empty() {
            continue;
        }
        let outcome = outcome_of(attrs.get("outcome").map(String::as_str));
        let base = TestResult::new(
            &id,
            outcome,
            clock_ms(attrs.get("duration").map(String::as_str)),
        );
        results.push(if outcome == TestOutcome::Fail {
            with_detail(
                base,
                &child_or_empty(body, "Message"),
                &child_or_empty(body, "StackTrace"),
                folder,
            )
        } else {
            base
        });
    }
    merge_results(results)
}

/// The test id each unit-test definition declares, keyed by its id attribute.
fn test_methods(xml: &str) -> HashMap<String, String> {
    let mut methods = HashMap::new();
    let (Ok(unit_re), Ok(method_re)) = (
        Regex::new(r"(?s)<UnitTest\b([^>]*)>(.*?)</UnitTest>"),
        Regex::new(r"<TestMethod\b([^>]*)/?>"),
    ) else {
        return methods;
    };
    for unit in unit_re.captures_iter(xml) {
        let attrs = xml_attrs(unit.get(1).map_or("", |m| m.as_str()));
        let Some(id) = attrs.get("id") else {
            continue;
        };
        let Some(method) = method_re.captures(unit.get(2).map_or("", |m| m.as_str())) else {
            continue;
        };
        let method_attrs = xml_attrs(method.get(1).map_or("", |m| m.as_str()));
        if let (Some(class), Some(name)) = (method_attrs.get("className"), method_attrs.get("name"))
        {
            let class = class.split(',').next().unwrap_or("");
            methods.insert(id.clone(), format!("{class}.{name}"));
        }
    }
    methods
}

/// The test name without its parameter list.
fn cut_parameters(name: &str) -> String {
    match name.find('(') {
        Some(at) => name[..at].to_owned(),
        None => name.to_owned(),
    }
}
