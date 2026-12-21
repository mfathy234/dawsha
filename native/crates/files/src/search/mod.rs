//! Find in files: the request checks, the git grep engine inside a repository, and the bounded walk everywhere else.

mod grep;
mod request;
mod walk;

use dawsha_git::repo_root;
use std::path::Path;
use std::time::{Duration, Instant};

pub use request::{
    include_patterns, is_catastrophic, matcher_for, matches_include, split_include,
    validate_search, Matcher, SearchRequest,
};

/// The most matches one search returns.
pub const MAX_MATCHES: usize = 500;
/// The most matches one file contributes.
pub const MAX_PER_FILE: usize = 60;
/// How many characters of a matching line are shown.
pub const SNIPPET_CHARS: usize = 240;
/// The time a walk may take.
pub const SEARCH_BUDGET: Duration = Duration::from_secs(3);
const BUDGET_CHECK_LINES: usize = 200;

/// A matching line: its 1-based number and its trimmed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub line: usize,
    pub text: String,
}

/// The matches of one file, in line order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFile {
    pub path: String,
    pub matches: Vec<SearchMatch>,
}

/// Which engine answered a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEngine {
    Git,
    Walk,
}

/// The files and matches a search found, and whether it stopped at a limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub files: Vec<SearchFile>,
    pub total: usize,
    pub truncated: bool,
    pub engine: SearchEngine,
}

/// The trimmed text of a line for a result list, cut to `SNIPPET_CHARS` characters with an ellipsis.
pub fn snippet(text: &str) -> String {
    let trimmed = text.strip_suffix('\r').unwrap_or(text).trim();
    if trimmed.chars().count() > SNIPPET_CHARS {
        let cut: String = trimmed.chars().take(SNIPPET_CHARS).collect();
        format!("{cut}…")
    } else {
        trimmed.to_string()
    }
}

/// Searches one file's text line by line, up to `room` matching lines. Stops early, flagged, once the deadline has passed.
pub fn search_text_until(
    text: &str,
    matcher: &Matcher,
    room: usize,
    deadline: Option<Instant>,
) -> (Vec<SearchMatch>, bool) {
    let mut out = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        if out.len() >= room {
            break;
        }
        if index % BUDGET_CHECK_LINES == 0 && deadline.is_some_and(|at| Instant::now() > at) {
            return (out, true);
        }
        if matcher.is_match(line) {
            out.push(SearchMatch {
                line: index + 1,
                text: snippet(line),
            });
        }
    }
    (out, false)
}

/// Find in files for a checkout: git grep inside a repository (when it can run the expression), the walk otherwise.
pub fn search_files(folder: &str, request: SearchRequest) -> Result<SearchResult, String> {
    let checked = validate_search(request)?;
    let folder_path = Path::new(folder);
    if let Some(root) = repo_root(folder) {
        if let Some(found) = grep::git_search(Path::new(&root), folder_path, &checked)? {
            return Ok(found);
        }
    }
    let matcher =
        matcher_for(&checked).ok_or_else(|| "Not a valid regular expression.".to_string())?;
    let outcome = walk::walk_search(
        folder_path,
        &checked,
        &matcher,
        Instant::now() + SEARCH_BUDGET,
    );
    Ok(SearchResult {
        files: outcome.files,
        total: outcome.total,
        truncated: outcome.truncated,
        engine: SearchEngine::Walk,
    })
}
