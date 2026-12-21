//! Regex evaluation with bounded output, match groups, and JavaScript-style flags.

use fancy_regex::RegexBuilder;
use std::collections::BTreeMap;

/// One match and its byte offsets into the input string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexMatch {
    /// Zero-based match index.
    pub index: usize,
    /// Starting byte offset in the Rust UTF-8 input string.
    pub start: usize,
    /// Ending byte offset in the Rust UTF-8 input string.
    pub end: usize,
    /// Full matched text.
    pub matched: String,
    /// Captured groups in numeric order.
    pub groups: Vec<Option<String>>,
    /// Captured groups keyed by their names.
    pub named_groups: BTreeMap<String, Option<String>>,
}
/// Regex results, replacement preview, and whether the output hit its cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexEvaluation {
    /// Match details, capped at 500.
    pub matches: Vec<RegexMatch>,
    /// Whether another match existed past the cap.
    pub truncated: bool,
    /// Replacement preview when a replacement string was supplied.
    pub replaced: Option<String>,
}

/// Evaluates a pattern with `g`, `i`, `m`, `s`, and `u` flags, capped at 500 matches.
pub fn evaluate_regex(
    pattern: &str,
    flags: &str,
    input: &str,
    replacement: Option<&str>,
) -> Result<RegexEvaluation, String> {
    let mut seen = String::new();
    for flag in flags.chars() {
        if !"gimsu".contains(flag) {
            return Err(format!("Invalid regular expression flag: {flag}"));
        }
        if seen.contains(flag) {
            return Err(format!("Duplicate regular expression flag: {flag}"));
        }
        seen.push(flag);
    }
    if pattern.is_empty() {
        return Ok(RegexEvaluation {
            matches: Vec::new(),
            truncated: false,
            replaced: replacement.map(|_| input.to_string()),
        });
    }
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(seen.contains('i'))
        .multi_line(seen.contains('m'))
        .dot_matches_new_line(seen.contains('s'))
        .build()
        .map_err(|error| error.to_string())?;
    let mut matches = Vec::new();
    let mut cursor = 0;
    while let Some(captures) = regex
        .captures_from_pos(input, cursor)
        .map_err(|error| error.to_string())?
    {
        let whole = captures
            .get(0)
            .ok_or_else(|| "A regex match was missing its text.".to_string())?;
        let index = matches.len();
        let groups = (1..captures.len())
            .map(|group| captures.get(group).map(|m| m.as_str().to_string()))
            .collect();
        let mut named_groups = BTreeMap::new();
        for name in regex.capture_names().flatten() {
            named_groups.insert(
                name.to_string(),
                captures.name(name).map(|m| m.as_str().to_string()),
            );
        }
        matches.push(RegexMatch {
            index,
            start: whole.start(),
            end: whole.end(),
            matched: whole.as_str().to_string(),
            groups,
            named_groups,
        });
        if !seen.contains('g') || matches.len() >= 500 {
            break;
        }
        cursor = if whole.end() == whole.start() {
            next_char_boundary(input, whole.end())
        } else {
            whole.end()
        };
        if cursor > input.len() {
            break;
        }
    }
    let truncated = if seen.contains('g') && matches.len() == 500 {
        let cursor = matches.last().map_or(0, |item| {
            if item.end == item.start {
                next_char_boundary(input, item.end)
            } else {
                item.end
            }
        });
        cursor <= input.len()
            && regex
                .captures_from_pos(input, cursor)
                .map_err(|error| error.to_string())?
                .is_some()
    } else {
        false
    };
    let replaced = replacement.map(|value| {
        if seen.contains('g') {
            regex.replace_all(input, value).to_string()
        } else {
            regex.replace(input, value).to_string()
        }
    });
    Ok(RegexEvaluation {
        matches,
        truncated,
        replaced,
    })
}

fn next_char_boundary(text: &str, at: usize) -> usize {
    text.get(at..)
        .and_then(|tail| tail.chars().next())
        .map_or(text.len().saturating_add(1), |ch| at + ch.len_utf8())
}
