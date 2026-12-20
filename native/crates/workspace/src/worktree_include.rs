//! The `.worktreeinclude` rules: which ignored local files a new worktree may copy, and which ones to suggest.

/// Build and dependency folders that are never part of local-file copying.
pub const WORKTREE_SKIP_DIRS: [&str; 10] = [
    "node_modules",
    "bin",
    "obj",
    "dist",
    "build",
    ".venv",
    "venv",
    "target",
    "vendor",
    ".git",
];

/// Whether a path is repository-relative and points inside the checkout, without any build or dependency folder.
pub fn is_worktree_local_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.contains('\\') || path.starts_with('/') {
        return false;
    }
    if has_drive_prefix(path) {
        return false;
    }
    path.split('/').all(|part| {
        !matches!(part, "" | "." | "..")
            && !WORKTREE_SKIP_DIRS.contains(&part.to_lowercase().as_str())
    })
}

fn has_drive_prefix(path: &str) -> bool {
    let mut chars = path.chars();
    matches!((chars.next(), chars.next()), (Some(letter), Some(':')) if letter.is_ascii_alphabetic())
}

/// The non-blank, non-comment lines of a `.worktreeinclude`, with a leading BOM and trailing unescaped spaces removed.
pub fn parse_worktree_include(text: &str) -> Vec<String> {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .map(trim_unescaped_spaces)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Cuts the trailing spaces at the first one that does not follow a backslash, as the `(?<!\\) +$` rule does.
fn trim_unescaped_spaces(line: &str) -> &str {
    let bytes = line.as_bytes();
    let content = line.trim_end_matches(' ').len();
    (content..bytes.len())
        .find(|&index| index == 0 || bytes[index - 1] != b'\\')
        .map_or(line, |index| &line[..index])
}

/// One piece of a compiled glob.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Literal(char),
    /// Any run of characters except `/`.
    Star,
    /// Any single character except `/`.
    AnyChar,
    /// Any run of characters, slashes included (`**` in the middle or end of a pattern).
    AnyRun,
    /// Zero or more whole path segments, each followed by a slash (`**/`).
    Segments,
    Class {
        negated: bool,
        items: Vec<(char, char)>,
    },
    /// A character class that cannot match, such as an inverted range.
    Invalid,
}

fn compile_glob(pattern: &str) -> Vec<Token> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let current = chars[index];
        match current {
            '\\' if index + 1 < chars.len() => {
                tokens.push(Token::Literal(chars[index + 1]));
                index += 2;
                continue;
            }
            '*' if globstar_at(&chars, index) => {
                if chars.get(index + 2) == Some(&'/') {
                    tokens.push(Token::Segments);
                    index += 3;
                } else {
                    tokens.push(Token::AnyRun);
                    index += 2;
                }
                continue;
            }
            '*' => tokens.push(Token::Star),
            '?' => tokens.push(Token::AnyChar),
            '[' => {
                if let Some(end) = chars[index + 1..].iter().position(|c| *c == ']') {
                    if end > 0 {
                        let body = &chars[index + 1..index + 1 + end];
                        tokens.push(class_token(body));
                        index += end + 2;
                        continue;
                    }
                }
                tokens.push(Token::Literal('['));
            }
            other => tokens.push(Token::Literal(other)),
        }
        index += 1;
    }
    tokens
}

/// Whether a `**` at `index` is a whole path segment: it starts a segment and ends at the pattern's end or a slash.
fn globstar_at(chars: &[char], index: usize) -> bool {
    chars.get(index + 1) == Some(&'*')
        && (index == 0 || chars[index - 1] == '/')
        && (index + 2 == chars.len() || chars.get(index + 2) == Some(&'/'))
}

fn class_token(body: &[char]) -> Token {
    let (negated, body) = match body.first() {
        Some('!') | Some('^') => (true, &body[1..]),
        _ => (false, body),
    };
    let mut items = Vec::new();
    let mut index = 0;
    while index < body.len() {
        let start = body[index];
        if index + 2 < body.len() && body[index + 1] == '-' {
            let end = body[index + 2];
            if start > end {
                return Token::Invalid;
            }
            items.push((start, end));
            index += 3;
        } else {
            items.push((start, start));
            index += 1;
        }
    }
    Token::Class { negated, items }
}

/// Every position a token sequence can end at, starting from `pos`.
fn ends_after(tokens: &[Token], path: &[char], pos: usize) -> Vec<usize> {
    let Some((first, rest)) = tokens.split_first() else {
        return vec![pos];
    };
    let mut results = Vec::new();
    for next in step(first, path, pos) {
        results.extend(ends_after(rest, path, next));
    }
    results
}

fn step(token: &Token, path: &[char], pos: usize) -> Vec<usize> {
    match token {
        Token::Literal(expected) => single(path.get(pos) == Some(expected), pos),
        Token::AnyChar => single(path.get(pos).is_some_and(|c| *c != '/'), pos),
        Token::Class { negated, items } => {
            let Some(character) = path.get(pos).filter(|c| **c != '/') else {
                return Vec::new();
            };
            let inside = items
                .iter()
                .any(|(low, high)| character >= low && character <= high);
            single(inside != *negated, pos)
        }
        Token::Invalid => Vec::new(),
        Token::Star => (pos..=segment_end(path, pos)).collect(),
        Token::AnyRun => (pos..=path.len()).collect(),
        Token::Segments => segment_run(path, pos),
    }
}

fn single(matched: bool, pos: usize) -> Vec<usize> {
    if matched {
        vec![pos + 1]
    } else {
        Vec::new()
    }
}

fn segment_end(path: &[char], pos: usize) -> usize {
    path[pos.min(path.len())..]
        .iter()
        .position(|c| *c == '/')
        .map_or(path.len(), |offset| pos + offset)
}

/// Zero or more `<one or more non-slash characters>/` groups, each end position included.
fn segment_run(path: &[char], pos: usize) -> Vec<usize> {
    let mut ends = vec![pos];
    let mut current = pos;
    loop {
        let end = segment_end(path, current);
        if end == current || end >= path.len() {
            break;
        }
        current = end + 1;
        ends.push(current);
    }
    ends
}

/// Whether one pattern matches the path: it must match from the start or from a segment boundary, and end at a boundary.
fn pattern_matches(pattern: &str, path: &str, anchored: bool, directory_only: bool) -> bool {
    let tokens = compile_glob(pattern);
    if tokens.contains(&Token::Invalid) {
        return false;
    }
    let chars: Vec<char> = path.chars().collect();
    let mut starts = vec![0usize];
    if !anchored {
        starts.extend(
            chars
                .iter()
                .enumerate()
                .filter(|(_, c)| **c == '/')
                .map(|(i, _)| i + 1),
        );
    }
    starts.into_iter().any(|start| {
        ends_after(&tokens, &chars, start).into_iter().any(|end| {
            if directory_only {
                chars.get(end) == Some(&'/')
            } else {
                end == chars.len() || chars.get(end) == Some(&'/')
            }
        })
    })
}

/// Whether a path is selected by the rules: the last rule that matches decides, and a leading `!` un-selects.
pub fn matches_worktree_include(path: &str, rules: &[String]) -> bool {
    if !is_worktree_local_path(path) {
        return false;
    }
    let mut included = false;
    for rule in rules {
        let (negate, raw) = match rule.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, rule.as_str()),
        };
        if raw.is_empty() {
            continue;
        }
        let anchored = raw.starts_with('/');
        let pattern = raw.strip_prefix('/').unwrap_or(raw);
        let pattern = pattern.strip_suffix('/').unwrap_or(pattern);
        if pattern.is_empty() {
            continue;
        }
        let anchored = anchored || pattern.contains('/');
        if pattern_matches(pattern, path, anchored, raw.ends_with('/')) {
            included = !negate;
        }
    }
    included
}

/// Ignored local configuration worth offering in `.worktreeinclude`: env files, local overrides and secrets, without examples, dependency trees or private keys.
pub fn suggest_local_files(paths: &[String]) -> Vec<String> {
    let mut found: Vec<String> = paths
        .iter()
        .filter(|path| is_suggestable(path))
        .cloned()
        .collect();
    found.sort();
    found.dedup();
    found
}

fn is_suggestable(path: &str) -> bool {
    if !is_worktree_local_path(path) {
        return false;
    }
    let lower = path.to_lowercase();
    if lower.ends_with(".pem") || lower.ends_with(".key") {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    if name == ".env.example" || name.starts_with(".env.example.") {
        return false;
    }
    is_env_file(&name)
        || name.ends_with(".local")
        || is_appsettings(&name)
        || matches!(
            name.as_str(),
            "local.settings.json"
                | "secrets.json"
                | ".npmrc"
                | ".yarnrc.yml"
                | "docker-compose.override.yml"
        )
        || is_config_local(&lower)
        || lower == ".vscode/settings.json"
        || lower.ends_with("/.vscode/settings.json")
}

fn is_env_file(name: &str) -> bool {
    name == ".env"
        || name
            .strip_prefix(".env.")
            .is_some_and(|rest| !rest.is_empty())
}

fn is_appsettings(name: &str) -> bool {
    name.strip_prefix("appsettings.")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|middle| !middle.is_empty())
}

fn is_config_local(lower: &str) -> bool {
    let parts: Vec<&str> = lower.split('/').collect();
    let [.., folder, file] = parts.as_slice() else {
        return false;
    };
    *folder == "config"
        && file
            .find(".local.")
            .is_some_and(|at| at > 0 && at + ".local.".len() < file.len())
}
