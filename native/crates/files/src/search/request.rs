//! A find-in-files request: its checks, the include globs that limit it to the project, and the matcher both search engines use.

use regex::{Captures, Regex, RegexBuilder};

/// The longest query a search accepts, in UTF-16 units.
pub const QUERY_MAX_UNITS: usize = 500;
/// The longest file filter a search accepts, in UTF-16 units.
pub const INCLUDE_MAX_UNITS: usize = 200;

/// What the user asked to find. `include` is a comma-separated list of globs, empty for every file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    pub query: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include: String,
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Splits an include list into its trimmed, slash-normalized globs.
pub fn split_include(include: &str) -> Vec<String> {
    include
        .split(',')
        .map(|part| part.trim().replace('\\', "/"))
        .filter(|part| !part.is_empty())
        .collect()
}

/// Whether a regular expression has a quantified group that holds a quantifier, the shape that can take exponential time.
pub fn is_catastrophic(source: &str) -> bool {
    let shape =
        r"\((?:\?:)?(?:[^()\\]|\\.)*(?:[+*]|\{\d+,\d*\})(?:[^()\\]|\\.)*\)(?:[+*]|\{\d+,\d*\})";
    Regex::new(shape)
        .map(|re| re.is_match(source))
        .unwrap_or(false)
}

/// Checks a request that came in from the renderer: its shape and sizes, that an include glob stays inside the checkout,
/// and that a regular expression is valid and not of the catastrophic shape.
pub fn validate_search(request: SearchRequest) -> Result<SearchRequest, String> {
    if request.query.trim().is_empty() {
        return Err("Type something to search for.".to_string());
    }
    if units(&request.query) > QUERY_MAX_UNITS || request.query.contains('\0') {
        return Err("That search text is too long.".to_string());
    }
    let include = request.include.trim().to_string();
    if units(&include) > INCLUDE_MAX_UNITS || include.contains('\0') {
        return Err("That file filter is too long.".to_string());
    }
    for pattern in split_include(&include) {
        let drive = pattern.len() >= 2
            && pattern.as_bytes()[1] == b':'
            && pattern.as_bytes()[0].is_ascii_alphabetic();
        if pattern.starts_with('/')
            || drive
            || pattern.split('/').any(|part| part == "..")
            || pattern.starts_with(':')
        {
            return Err("The file filter must stay inside this checkout.".to_string());
        }
    }
    if request.regex {
        if is_catastrophic(&request.query) {
            return Err("That regular expression can take far too long to run (a repeated group that repeats inside). Simplify it.".to_string());
        }
        if let Err(error) = Regex::new(&request.query) {
            return Err(format!("Not a valid regular expression: {error}"));
        }
    }
    Ok(SearchRequest { include, ..request })
}

/// Include patterns as globs rooted in the checkout: one without a slash matches in any folder, like a .gitignore line.
pub fn include_patterns(include: &str, scope: &str) -> Vec<String> {
    let base = if scope.is_empty() {
        String::new()
    } else {
        format!("{}/", scope.trim_end_matches('/'))
    };
    split_include(include)
        .into_iter()
        .map(|pattern| {
            let rooted = pattern.strip_prefix("./").unwrap_or(&pattern);
            let rooted = rooted.strip_prefix('/').unwrap_or(rooted);
            let trimmed = if rooted.ends_with('/') {
                format!("{rooted}**")
            } else {
                rooted.to_string()
            };
            if trimmed.contains('/') {
                format!("{base}{trimmed}")
            } else {
                format!("{base}**/{trimmed}")
            }
        })
        .collect()
}

/// A glob as a case-insensitive anchored expression: `*` stays in one folder, `**/` spans folders, `?` is one character.
pub fn glob_to_regex(glob: &str) -> Option<Regex> {
    let chars: Vec<char> = glob.chars().collect();
    let mut source = String::new();
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '*' if chars.get(at + 1) == Some(&'*') => {
                at += 1;
                if chars.get(at + 1) == Some(&'/') {
                    at += 1;
                    source.push_str("(?:.*/)?");
                } else {
                    source.push_str(".*");
                }
            }
            '*' => source.push_str("[^/]*"),
            '?' => source.push_str("[^/]"),
            other => source.push_str(&regex::escape(&other.to_string())),
        }
        at += 1;
    }
    RegexBuilder::new(&format!("^{source}$"))
        .case_insensitive(true)
        .build()
        .ok()
}

/// Whether a project-relative path passes the include list (an empty list passes everything).
pub fn matches_include(path: &str, include: &str, scope: &str) -> bool {
    let patterns = include_patterns(include, scope);
    patterns.is_empty()
        || patterns
            .iter()
            .any(|pattern| glob_to_regex(pattern).is_some_and(|re| re.is_match(path)))
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The matcher a request means, for both engines: its expression, case rule and whole-word rule.
#[derive(Debug, Clone)]
pub struct Matcher {
    re: Regex,
    whole_word: bool,
}

impl Matcher {
    /// Every match in a line with its capture groups (empty matches included), passing the whole-word rule.
    pub fn captures<'t>(&self, line: &'t str) -> Vec<Captures<'t>> {
        self.re
            .captures_iter(line)
            .filter(|caps| {
                !self.whole_word
                    || caps
                        .get(0)
                        .is_some_and(|found| word_bounded(line, found.start(), found.end()))
            })
            .collect()
    }

    /// Whether the expression names any capture group.
    pub fn has_named_groups(&self) -> bool {
        self.re.capture_names().any(|name| name.is_some())
    }

    /// Every non-empty match in a line, as byte ranges, passing the whole-word rule.
    pub fn ranges(&self, line: &str) -> Vec<(usize, usize)> {
        self.captures(line)
            .iter()
            .filter_map(|caps| caps.get(0))
            .filter(|found| found.end() > found.start())
            .map(|found| (found.start(), found.end()))
            .collect()
    }

    /// Whether a line has a match.
    pub fn is_match(&self, line: &str) -> bool {
        !self.ranges(line).is_empty()
    }
}

fn word_bounded(line: &str, start: usize, end: usize) -> bool {
    let before = line[..start].chars().next_back().is_some_and(is_word);
    let after = line[end..].chars().next().is_some_and(is_word);
    !before && !after
}

/// The matcher for a request, or None when its regular expression does not compile.
pub fn matcher_for(request: &SearchRequest) -> Option<Matcher> {
    let body = if request.regex {
        request.query.clone()
    } else {
        regex::escape(&request.query)
    };
    let re = RegexBuilder::new(&body)
        .case_insensitive(!request.match_case)
        .build()
        .ok()?;
    Some(Matcher {
        re,
        whole_word: request.whole_word,
    })
}
