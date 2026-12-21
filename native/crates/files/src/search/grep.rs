//! Find in files through `git grep` inside a repository: tracked and untracked files, minus ignored ones, with a time and output limit.

use super::request::{include_patterns, SearchRequest};
use super::{
    snippet, SearchEngine, SearchFile, SearchMatch, SearchResult, MAX_MATCHES, MAX_PER_FILE,
};
use regex::Regex;

use crate::git_run::{run_git_plain, GitRun};
use std::path::Path;

use dawsha_git::QUICK_TIMEOUT;
use std::time::Duration;

const GREP_TIMEOUT: Duration = Duration::from_secs(20);

/// The arguments for `git grep`, run from the repository root. A regular expression uses PCRE (-P), so it means what the JavaScript
/// expression means; untracked files are included and ignored ones are not.
pub fn build_grep_args(request: &SearchRequest, scope: &str) -> Vec<String> {
    let patterns = include_patterns(&request.include, scope);
    let pathspec: Vec<String> = if !patterns.is_empty() {
        patterns
            .iter()
            .map(|pattern| format!(":(glob){pattern}"))
            .collect()
    } else if scope.is_empty() {
        vec![".".to_string()]
    } else {
        vec![format!(":(glob){scope}/**")]
    };
    let mut args: Vec<String> = [
        "--no-pager",
        "grep",
        "-I",
        "-n",
        "--null",
        "--untracked",
        "--exclude-standard",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if !request.match_case {
        args.push("-i".to_string());
    }
    if request.whole_word {
        args.push("-w".to_string());
    }
    args.push(if request.regex { "-P" } else { "-F" }.to_string());
    args.push("-e".to_string());
    args.push(request.query.clone());
    args.push("--".to_string());
    args.extend(pathspec);
    args
}

/// Whether git says it cannot run the PCRE engine, so the walk should answer instead.
pub fn pcre_unsupported(stderr: &str) -> bool {
    Regex::new(r"(?i)perl-compatible|libpcre|\bpcre\b").is_ok_and(|re| re.is_match(stderr))
}

/// Reads `git grep -n --null` output (`path NUL line NUL text`), grouped by file and capped; the total counts what was dropped too.
pub fn parse_grep_output(stdout: &str, cap: usize) -> (Vec<SearchFile>, usize, bool) {
    let mut files: Vec<SearchFile> = Vec::new();
    let mut total = 0usize;
    let mut kept = 0usize;
    for record in stdout.split('\n') {
        let Some((path, rest)) = record.split_once('\0') else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let Some((number, text)) = rest.split_once('\0') else {
            continue;
        };
        let Ok(line) = number.parse::<usize>() else {
            continue;
        };
        total += 1;
        if kept >= cap {
            continue;
        }
        let index = match files.iter().position(|file| file.path == path) {
            Some(index) => index,
            None => {
                files.push(SearchFile {
                    path: path.to_string(),
                    matches: Vec::new(),
                });
                files.len() - 1
            }
        };
        let Some(file) = files.get_mut(index) else {
            continue;
        };
        if file.matches.len() >= MAX_PER_FILE {
            continue;
        }
        file.matches.push(SearchMatch {
            line,
            text: snippet(text),
        });
        kept += 1;
    }
    let truncated = total > kept;
    (
        files
            .into_iter()
            .filter(|file| !file.matches.is_empty())
            .collect(),
        total,
        truncated,
    )
}

/// The search through git, or None when git cannot run the expression engine the request needs (the caller then walks).
pub fn git_search(
    root: &Path,
    folder: &Path,
    request: &SearchRequest,
) -> Result<Option<SearchResult>, String> {
    let scope = run_git_plain(folder, &["rev-parse", "--show-prefix"], QUICK_TIMEOUT)
        .ok()
        .map(|run| {
            String::from_utf8_lossy(&run.stdout)
                .trim()
                .trim_end_matches('/')
                .to_string()
        })
        .unwrap_or_default();
    let args = build_grep_args(request, &scope);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let run: GitRun = run_git_plain(root, &refs, GREP_TIMEOUT)?;
    if request.regex && !run.succeeded() && run.code != Some(1) && pcre_unsupported(&run.stderr) {
        return Ok(None);
    }
    if !matches!(run.code, Some(0) | Some(1)) && !run.overflow && run.stdout.is_empty() {
        let message = run
            .stderr
            .trim()
            .lines()
            .next()
            .unwrap_or("The search failed.")
            .to_string();
        return Err(message);
    }
    let text = String::from_utf8_lossy(&run.stdout);
    let (files, total, truncated) = parse_grep_output(&text, MAX_MATCHES);
    Ok(Some(SearchResult {
        files,
        total,
        truncated: truncated || run.overflow,
        engine: SearchEngine::Git,
    }))
}
