//! Find in the terminal: matches over the history rows, wrapped rows joined, with a bounded pattern.

use dawsha_core::message::HistoryRow;
use regex::{Regex, RegexBuilder};

const QUERY_CHARS: usize = 200;
const PATTERN_BYTES: usize = 1 << 20;
pub const MATCHES_MAX: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Case,
    Word,
    Regex,
}

/// One match: the characters it covers on each row it touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub spans: Vec<(usize, usize, usize)>,
}

#[derive(Debug, Default)]
pub struct Find {
    pub query: String,
    pub options: Options,
    pub found: Vec<Match>,
    pub current: usize,
}

impl Find {
    /// The words beside the field.
    pub fn count_label(&self) -> String {
        let total = self.found.len();
        if self.query.is_empty() {
            String::new()
        } else if pattern(&self.query, self.options).is_none() {
            "Invalid pattern".into()
        } else if total == 0 {
            "No results".into()
        } else if total >= MATCHES_MAX {
            format!("{} of {}+", self.current + 1, MATCHES_MAX - 1)
        } else {
            format!("{} of {total}", self.current + 1)
        }
    }
}

/// The compiled search, or none for an empty or unusable one.
pub fn pattern(query: &str, options: Options) -> Option<Regex> {
    if query.is_empty() || query.chars().count() > QUERY_CHARS {
        return None;
    }
    let source = if options.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    RegexBuilder::new(&source)
        .case_insensitive(!options.case)
        .size_limit(PATTERN_BYTES)
        .dfa_size_limit(PATTERN_BYTES)
        .build()
        .ok()
}

/// The character ranges of one line that match.
pub fn ranges(pattern: &Regex, word: bool, line: &str) -> Vec<(usize, usize)> {
    let inside_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let (mut bytes, mut chars) = (0, 0);
    pattern
        .find_iter(line)
        .filter(|found| !found.as_str().is_empty())
        .filter(|found| {
            !word
                || !inside_word(line[..found.start()].chars().next_back())
                    && !inside_word(line[found.end()..].chars().next())
        })
        .take(MATCHES_MAX)
        .map(|found| {
            chars += line[bytes..found.start()].chars().count();
            let start = chars;
            chars += found.as_str().chars().count();
            bytes = found.end();
            (start, chars)
        })
        .collect()
}

/// Every match in the history, oldest first; past [`MATCHES_MAX`] the newest are kept.
pub fn search(rows: &[HistoryRow], query: &str, options: Options) -> Vec<Match> {
    let Some(pattern) = pattern(query, options) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from < rows.len() {
        let mut to = from + 1;
        while to < rows.len() && rows[to].wrapped {
            to += 1;
        }
        let line: String = rows[from..to].iter().map(|row| row.text.as_str()).collect();
        for (start, end) in ranges(&pattern, options.word, &line) {
            let mut spans = Vec::new();
            let mut offset = 0;
            for (row, printed) in rows.iter().enumerate().take(to).skip(from) {
                let next = offset + printed.text.chars().count();
                if start < next && end > offset {
                    spans.push((row, start.max(offset) - offset, end.min(next) - offset));
                }
                offset = next;
            }
            out.push(Match { spans });
        }
        from = to;
    }
    out.split_off(out.len().saturating_sub(MATCHES_MAX))
}
