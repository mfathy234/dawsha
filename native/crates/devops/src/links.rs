//! Reads the links between pull requests and work items: closing keywords in a description and Azure artifact links.

use serde::Deserialize;

/// One relation an Azure work item lists, such as an artifact link.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
pub struct Relation {
    pub rel: Option<String>,
    pub url: Option<String>,
}

const CLOSING_WORDS: [&str; 9] = [
    "closes", "closed", "close", "fixes", "fixed", "fix", "resolves", "resolved", "resolve",
];

/// The pull request ids an Azure work item points at through its artifact links, without repeats.
pub fn pull_request_ids_from_relations(relations: &[Relation]) -> Vec<u64> {
    let mut ids = Vec::new();
    for relation in relations {
        if relation.rel.as_deref() != Some("ArtifactLink") {
            continue;
        }
        let Some(id) = relation.url.as_deref().and_then(pull_request_artifact_id) else {
            continue;
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn pull_request_artifact_id(url: &str) -> Option<u64> {
    let lower = url.to_ascii_lowercase().replace("%2f", "/");
    let rest = lower.strip_prefix("vstfs:///git/pullrequestid/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() != 3 {
        return None;
    }
    let segments_ok = parts[..2]
        .iter()
        .all(|part| !part.is_empty() && !part.contains('%'));
    let digits = parts[2];
    if !segments_ok || digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The issue numbers a pull request description closes with "Closes #12", "Fixes #12" or "Resolves #12", without repeats.
pub fn closing_issue_numbers(body: &str) -> Vec<u64> {
    let chars: Vec<char> = body.chars().collect();
    let mut numbers = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        match closing_at(&chars, index) {
            Some((number, end)) => {
                if !numbers.contains(&number) {
                    numbers.push(number);
                }
                index = end;
            }
            None => index += 1,
        }
    }
    numbers
}

fn closing_at(chars: &[char], start: usize) -> Option<(u64, usize)> {
    if start > 0 && (is_word(chars[start - 1]) || matches!(chars[start - 1], '/' | '#')) {
        return None;
    }
    CLOSING_WORDS.iter().find_map(|word| {
        if !matches_word(chars, start, word) {
            return None;
        }
        issue_after(chars, start + word.chars().count())
    })
}

fn matches_word(chars: &[char], start: usize, word: &str) -> bool {
    let length = word.chars().count();
    start + length <= chars.len()
        && chars[start..start + length]
            .iter()
            .zip(word.chars())
            .all(|(actual, expected)| actual.to_ascii_lowercase() == expected)
}

fn issue_after(chars: &[char], from: usize) -> Option<(u64, usize)> {
    let mut index = skip_spaces(chars, from);
    if chars.get(index) == Some(&':') {
        let after_colon = index + 1;
        index = skip_spaces(chars, after_colon);
        if index == after_colon {
            return None;
        }
    } else if index == from {
        return None;
    }
    if chars.get(index) != Some(&'#') {
        return None;
    }
    let digits_start = index + 1;
    let mut end = digits_start;
    while chars.get(end).is_some_and(char::is_ascii_digit) {
        end += 1;
    }
    if end == digits_start || chars.get(end).is_some_and(|c| is_word(*c)) {
        return None;
    }
    let digits: String = chars[digits_start..end].iter().collect();
    digits.parse().ok().map(|number| (number, end))
}

fn skip_spaces(chars: &[char], mut index: usize) -> usize {
    while chars.get(index).is_some_and(|c| c.is_whitespace()) {
        index += 1;
    }
    index
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
