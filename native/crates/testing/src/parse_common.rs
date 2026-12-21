//! Helpers the report readers share: XML text, failure details, project-relative paths and merging of repeated results.

use crate::model::{TestOutcome, TestResult};
use crate::pattern::{is_match, Pattern};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const MESSAGE_LIMIT: usize = 4000;
const STACK_LIMIT: usize = 6000;

static CDATA: Pattern = LazyLock::new(|| Regex::new(r"(?s)<!\[CDATA\[(.*?)\]\]>").ok());
static ENTITY: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos);").ok());
static ATTR: Pattern = LazyLock::new(|| Regex::new(r#"([\w:.-]+)\s*=\s*"([^"]*)""#).ok());
static ANSI: Pattern = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*m").ok());
static EXPECTED: Pattern =
    LazyLock::new(|| Regex::new(r"(?im)^\s*Expected(?: value)?:\s*(.+)$").ok());
static ACTUAL: Pattern =
    LazyLock::new(|| Regex::new(r"(?im)^\s*(?:Actual|But was|Received):\s*(.+)$").ok());
static EQUALITY: Pattern = LazyLock::new(|| {
    Regex::new(
        r"(?i)expected\s+(.+?)\s+to (?:be|equal|deeply equal|strictly equal)\s+(.+?)(?:\s+//|\n|$)",
    )
    .ok()
});
static PY_ASSERT: Pattern =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(?:E\s+)?assert\s+(.+?)\s+==\s+(.+)$").ok());
static SKIP_FRAME: Pattern = LazyLock::new(|| {
    Regex::new(r"(?i)node_modules|[\\/]dist[\\/]|\bat .*System\.|Microsoft\.|xunit|nunit").ok()
});
static DOTNET_FRAME: Pattern = LazyLock::new(|| Regex::new(r" in (.+?\.\w+):line (\d+)").ok());
static SCRIPT_FRAME: Pattern =
    LazyLock::new(|| Regex::new(r"\(?((?:[A-Za-z]:)?[^()\s:]+\.[cm]?[jt]sx?):(\d+):\d+\)?").ok());
static PY_FRAME: Pattern =
    LazyLock::new(|| Regex::new(r#"((?:[A-Za-z]:)?[^\s:"]+\.py):(\d+)"#).ok());
static DRIVE_ABSOLUTE: Pattern = LazyLock::new(|| Regex::new(r"^[A-Za-z]:/").ok());

/// Decodes the XML entities and CDATA sections of a text node.
pub fn xml_text(value: &str) -> String {
    let unwrapped = match CDATA.as_ref() {
        Some(re) => re.replace_all(value, "$1").into_owned(),
        None => value.to_owned(),
    };
    match ENTITY.as_ref() {
        Some(re) => re
            .replace_all(&unwrapped, |captures: &regex::Captures<'_>| {
                decode_entity(&captures[1]).unwrap_or_else(|| captures[0].to_owned())
            })
            .into_owned(),
        None => unwrapped,
    }
}

fn decode_entity(code: &str) -> Option<String> {
    if let Some(digits) = code.strip_prefix('#') {
        let point = match digits.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => digits.parse::<u32>().ok()?,
        };
        if point == 0 || point >= 0x11_0000 {
            return None;
        }
        return char::from_u32(point).map(String::from);
    }
    match code.to_ascii_lowercase().as_str() {
        "amp" => Some("&".to_owned()),
        "lt" => Some("<".to_owned()),
        "gt" => Some(">".to_owned()),
        "quot" => Some("\"".to_owned()),
        "apos" => Some("'".to_owned()),
        _ => None,
    }
}

/// The attributes of an XML tag's text, decoded.
pub fn xml_attrs(source: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    if let Some(re) = ATTR.as_ref() {
        for captures in re.captures_iter(source) {
            attrs.insert(captures[1].to_owned(), xml_text(&captures[2]));
        }
    }
    attrs
}

/// The trimmed, decoded text of the first child element with this tag name.
pub fn xml_child(body: &str, tag: &str) -> Option<String> {
    let pattern = Regex::new(&format!(
        r"(?s)<{}\b[^>]*>(.*?)</{}>",
        regex::escape(tag),
        regex::escape(tag)
    ))
    .ok()?;
    pattern
        .captures(body)
        .map(|captures| xml_text(&captures[1]).trim().to_owned())
}

/// Several rows with one id (a theory's cases) become one result: the worst outcome wins and times add up.
pub fn merge_results(results: Vec<TestResult>) -> Vec<TestResult> {
    let mut merged: Vec<TestResult> = Vec::new();
    for next in results {
        match merged.iter().position(|known| known.id == next.id) {
            None => merged.push(next),
            Some(index) => {
                let known = merged[index].clone();
                let worse = if rank(next.outcome) > rank(known.outcome) {
                    next.clone()
                } else {
                    known.clone()
                };
                merged[index] = TestResult {
                    ms: known.ms.saturating_add(next.ms),
                    ..worse
                };
            }
        }
    }
    merged
}

fn rank(outcome: TestOutcome) -> u8 {
    match outcome {
        TestOutcome::Skip => 0,
        TestOutcome::Pass => 1,
        TestOutcome::Fail => 2,
    }
}

/// The expected and actual values a failure message states, when it states them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpectedActual {
    pub expected: Option<String>,
    pub actual: Option<String>,
}

fn first_group(pattern: &Pattern, text: &str) -> Option<String> {
    let captures = pattern.as_ref()?.captures(text)?;
    Some(captures.get(1)?.as_str().trim().to_owned())
}

/// Reads the expected and actual values out of a failure message in the usual assertion styles.
pub fn expected_actual(message: &str) -> ExpectedActual {
    let clean = match ANSI.as_ref() {
        Some(re) => re.replace_all(message, "").into_owned(),
        None => message.to_owned(),
    };
    let expected = first_group(&EXPECTED, &clean);
    let actual = first_group(&ACTUAL, &clean);
    if expected.is_some() && actual.is_some() {
        return ExpectedActual { expected, actual };
    }
    if let Some(captures) = EQUALITY.as_ref().and_then(|re| re.captures(&clean)) {
        return ExpectedActual {
            actual: Some(captures[1].trim().to_owned()),
            expected: Some(captures[2].trim().to_owned()),
        };
    }
    if let Some(captures) = PY_ASSERT.as_ref().and_then(|re| re.captures(&clean)) {
        return ExpectedActual {
            actual: Some(captures[1].trim().to_owned()),
            expected: Some(captures[2].trim().to_owned()),
        };
    }
    ExpectedActual::default()
}

/// The first project-file frame of a stack, as its file and 1-based line.
pub fn stack_location(stack: &str) -> Option<(String, u32)> {
    for line in stack.lines() {
        if is_match(&SKIP_FRAME, line) {
            continue;
        }
        if let Some(found) = frame(&DOTNET_FRAME, line, 1, 2) {
            return Some(found);
        }
        if let Some(found) = frame(&SCRIPT_FRAME, line, 1, 2) {
            return Some(found);
        }
        if let Some(found) = frame(&PY_FRAME, line, 1, 2) {
            return Some(found);
        }
    }
    None
}

fn frame(
    pattern: &Pattern,
    line: &str,
    file_group: usize,
    line_group: usize,
) -> Option<(String, u32)> {
    let captures = pattern.as_ref()?.captures(line)?;
    let file = captures.get(file_group)?.as_str().to_owned();
    let number = captures.get(line_group)?.as_str().parse::<u32>().ok()?;
    Some((file, number))
}

/// A path relative to the project folder, with `/` separators; `None` for an absolute path outside it.
pub fn to_project_relative(file: &str, folder: &str) -> Option<String> {
    let flat = file.replace('\\', "/");
    let root = folder.replace('\\', "/").trim_end_matches('/').to_owned();
    if is_match(&DRIVE_ABSOLUTE, &flat) || flat.starts_with('/') {
        let rest = strip_prefix_ignore_case(&flat, &format!("{root}/"))?;
        return Some(rest.to_owned());
    }
    Some(flat.strip_prefix("./").map(str::to_owned).unwrap_or(flat))
}

/// Strips a prefix comparing characters without regard to case; `None` when the text does not start with it.
pub fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut rest = text;
    for wanted in prefix.chars() {
        let got = rest.chars().next()?;
        if !got.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        rest = &rest[got.len_utf8()..];
    }
    Some(rest)
}

/// The first `count` characters of a text, cut at a character boundary.
pub fn truncate_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// Adds the failure details of one failed result: its message, stack, expected and actual, and where it failed.
pub fn with_detail(result: TestResult, message: &str, stack: &str, folder: &str) -> TestResult {
    let where_text = if stack.is_empty() { message } else { stack };
    let location = stack_location(where_text);
    let project_file = location
        .as_ref()
        .and_then(|(file, line)| to_project_relative(file, folder).map(|rel| (rel, *line)));
    let values = expected_actual(message);
    TestResult {
        message: Some(truncate_chars(message, MESSAGE_LIMIT)),
        stack: (!stack.is_empty()).then(|| truncate_chars(stack, STACK_LIMIT)),
        expected: values.expected,
        actual: values.actual,
        file: project_file.as_ref().map(|(rel, _)| rel.clone()),
        line: project_file.map(|(_, line)| line),
        ..result
    }
}
