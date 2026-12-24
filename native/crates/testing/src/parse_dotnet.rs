//! Reads the output of `dotnet test --list-tests`: one fully qualified name per indented line after the header.

use crate::model::{TestCase, TestFramework};
use regex::Regex;
use std::collections::HashSet;

fn cut_parameters(line: &str) -> &str {
    match line.find('(') {
        Some(at) => &line[..at],
        None => line,
    }
}

/// The tests a `--list-tests` run printed; no header means no tests.
pub fn parse_dotnet_list(text: &str) -> Vec<TestCase> {
    let Ok(header) = Regex::new(r"(?i)The following Tests are available:") else {
        return Vec::new();
    };
    let Some(found) = header.find(text) else {
        return Vec::new();
    };
    let mut tests = Vec::new();
    let mut seen = HashSet::new();
    for raw in text[found.start()..].lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || !raw.starts_with(char::is_whitespace) {
            continue;
        }
        let id = cut_parameters(line);
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let (name, group) = match id.rfind('.') {
            None => (id, String::new()),
            Some(dot) => {
                let start = id[..dot].rfind('.').map_or(0, |at| at + 1);
                (&id[dot + 1..], id[start..dot].to_owned())
            }
        };
        tests.push(TestCase::new(id, TestFramework::Dotnet, name, &group));
    }
    tests
}
