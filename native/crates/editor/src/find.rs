//! Find and replace in a buffer: plain text, case, whole words, or a regular expression with lookaround (fancy-regex). Matches are character offsets.

use crate::buffer::{Buffer, Change};
use fancy_regex::{Regex, RegexBuilder};
use std::fmt;
use std::ops::Range;

/// The switches the find widget offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// Why a search could not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindError {
    InvalidPattern(String),
}

impl fmt::Display for FindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FindError::InvalidPattern(reason) => {
                write!(f, "The search pattern is not valid: {reason}")
            }
        }
    }
}

impl std::error::Error for FindError {}

/// The most backtracking steps one search step may take, so a bad pattern ends with an error.
const BACKTRACK_LIMIT: usize = 100_000;

const WORD_CHAR: &str = r"[\p{L}\p{N}_]";

fn pattern_for(query: &str, options: FindOptions) -> String {
    let body = if options.regex {
        query.to_string()
    } else {
        fancy_regex::escape(query).into_owned()
    };
    let bounded = if options.whole_word {
        format!("(?<!{WORD_CHAR})(?:{body})(?!{WORD_CHAR})")
    } else {
        body
    };
    if options.case_sensitive {
        bounded
    } else {
        format!("(?i){bounded}")
    }
}

fn compile(query: &str, options: FindOptions) -> Result<Regex, FindError> {
    RegexBuilder::new(&pattern_for(query, options))
        .backtrack_limit(BACKTRACK_LIMIT)
        .build()
        .map_err(|error| FindError::InvalidPattern(error.to_string()))
}

/// Every non-empty match of `query` in the buffer, in order. An empty query matches nothing.
pub fn find_all(
    buffer: &Buffer,
    query: &str,
    options: FindOptions,
) -> Result<Vec<Range<usize>>, FindError> {
    find_bounded(buffer, query, options, usize::MAX)
}

/// [`find_all`] that stops after `limit` matches.
pub fn find_bounded(
    buffer: &Buffer,
    query: &str,
    options: FindOptions,
    limit: usize,
) -> Result<Vec<Range<usize>>, FindError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let regex = compile(query, options)?;
    let text = buffer.text();
    let mut matches = Vec::new();
    for found in regex.find_iter(&text) {
        let found = found.map_err(|error| FindError::InvalidPattern(error.to_string()))?;
        if found.start() == found.end() {
            continue;
        }
        matches.push(buffer.byte_to_char(found.start())..buffer.byte_to_char(found.end()));
        if matches.len() >= limit {
            break;
        }
    }
    Ok(matches)
}

/// The first match that starts at or after `from`, wrapping to the first match when there is none after it.
pub fn next_match(matches: &[Range<usize>], from: usize) -> Option<Range<usize>> {
    matches
        .iter()
        .find(|range| range.start >= from)
        .or_else(|| matches.first())
        .cloned()
}

/// The changes that replace every match with `replacement`. In regex mode `$1`-style references expand from each match's groups.
pub fn replace_all(
    buffer: &Buffer,
    query: &str,
    replacement: &str,
    options: FindOptions,
) -> Result<Vec<Change>, FindError> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let regex = compile(query, options)?;
    let text = buffer.text();
    let mut changes = Vec::new();
    for captures in regex.captures_iter(text.as_str()) {
        let captures = captures.map_err(|error| FindError::InvalidPattern(error.to_string()))?;
        let Some(whole) = captures.get(0) else {
            continue;
        };
        if whole.start() == whole.end() {
            continue;
        }
        let mut text_out = String::new();
        if options.regex {
            captures.expand(replacement, &mut text_out);
        } else {
            text_out.push_str(replacement);
        }
        let start = buffer.byte_to_char(whole.start());
        let end = buffer.byte_to_char(whole.end());
        changes.push(Change {
            start,
            end,
            text: text_out,
        });
    }
    Ok(changes)
}

/// How many matches the query has in the buffer, for the find widget's "n of m" count.
pub fn count_matches(
    buffer: &Buffer,
    query: &str,
    options: FindOptions,
) -> Result<usize, FindError> {
    find_all(buffer, query, options).map(|matches| matches.len())
}
