//! Parses `git status --porcelain=v2 -z --branch` and `git diff --numstat -z` output.

/// One changed path in the working tree, with its line counts once they are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitFileEntry {
    pub path: String,
    pub orig_path: Option<String>,
    pub index: char,
    pub worktree: char,
    pub untracked: bool,
    pub conflicted: bool,
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

/// The branch header and the changed files of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitStatusInfo {
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u64,
    pub behind: u64,
    pub files: Vec<GitFileEntry>,
}

/// A repository's status together with the root folder git reported for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoStatus {
    pub root: String,
    pub info: GitStatusInfo,
}

/// A file count record from `git diff --numstat -z`; a binary file has no counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumstatEntry {
    pub path: String,
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

fn empty_entry(path: &str) -> GitFileEntry {
    GitFileEntry {
        path: path.to_string(),
        orig_path: None,
        index: '.',
        worktree: '.',
        untracked: false,
        conflicted: false,
        added: None,
        removed: None,
    }
}

fn status_char(record: &str, position: usize) -> char {
    record
        .as_bytes()
        .get(position)
        .map_or('.', |byte| char::from(*byte))
}

/// The text after the first `fields` space-separated fields, keeping any spaces inside the last one.
fn after_fields(record: &str, fields: usize) -> &str {
    (0..fields)
        .try_fold(record, |rest, _| {
            rest.split_once(' ').map(|(_, after)| after)
        })
        .unwrap_or("")
}

fn parse_ahead_behind(value: &str) -> Option<(u64, u64)> {
    let (ahead, behind) = value.strip_prefix('+')?.split_once(" -")?;
    let digits = |text: &str| -> Option<u64> {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    Some((digits(ahead)?, digits(behind)?))
}

fn apply_header(info: &mut GitStatusInfo, line: &str) {
    let mut parts = line.splitn(3, ' ');
    let _marker = parts.next();
    let key = parts.next().unwrap_or("");
    let value = parts.next().unwrap_or("");
    match key {
        "branch.head" => {
            info.branch = (value != "(detached)").then(|| value.to_string());
        }
        "branch.upstream" => info.upstream = Some(value.to_string()),
        "branch.ab" => {
            if let Some((ahead, behind)) = parse_ahead_behind(value) {
                info.ahead = ahead;
                info.behind = behind;
            }
        }
        _ => {}
    }
}

/// Parses NUL separated porcelain v2 status records, including the branch header and rename pairs.
pub fn parse_status_v2(text: &str) -> GitStatusInfo {
    let records: Vec<&str> = text.split('\0').collect();
    let mut info = GitStatusInfo::default();
    let mut i = 0;
    while let Some(record) = records.get(i).copied() {
        i += 1;
        match record.chars().next() {
            Some('#') => apply_header(&mut info, record),
            Some('?') => info.files.push(GitFileEntry {
                untracked: true,
                index: '?',
                worktree: '?',
                ..empty_entry(record.get(2..).unwrap_or(""))
            }),
            Some('1') => info.files.push(GitFileEntry {
                index: status_char(record, 2),
                worktree: status_char(record, 3),
                ..empty_entry(after_fields(record, 8))
            }),
            Some('2') => {
                let orig_path = records.get(i).map(|next| next.to_string());
                i += 1;
                info.files.push(GitFileEntry {
                    orig_path,
                    index: status_char(record, 2),
                    worktree: status_char(record, 3),
                    ..empty_entry(after_fields(record, 9))
                });
            }
            Some('u') => info.files.push(GitFileEntry {
                index: status_char(record, 2),
                worktree: status_char(record, 3),
                conflicted: true,
                ..empty_entry(after_fields(record, 10))
            }),
            _ => {}
        }
    }
    info
}

fn count(raw: &str) -> Option<u64> {
    (!raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| raw.parse().ok())
        .flatten()
}

/// Parses NUL separated numstat records. A rename writes an empty path followed by the old and new names.
pub fn parse_numstat_z(text: &str) -> Vec<NumstatEntry> {
    let records: Vec<&str> = text.split('\0').collect();
    let mut entries = Vec::new();
    let mut i = 0;
    while let Some(record) = records.get(i).copied() {
        let current = i;
        i += 1;
        if record.is_empty() {
            continue;
        }
        let Some(first) = record.find('\t') else {
            continue;
        };
        let Some(second) = record[first + 1..]
            .find('\t')
            .map(|offset| first + 1 + offset)
        else {
            continue;
        };
        let mut path = &record[second + 1..];
        if path.is_empty() {
            path = records.get(current + 2).copied().unwrap_or("");
            i += 2;
        }
        if !path.is_empty() {
            entries.push(NumstatEntry {
                path: path.to_string(),
                added: count(&record[..first]),
                removed: count(&record[first + 1..second]),
            });
        }
    }
    entries
}

/// Gives each file the line counts of its numstat record, leaving files without one unchanged.
pub fn with_counts(files: Vec<GitFileEntry>, counts: &[NumstatEntry]) -> Vec<GitFileEntry> {
    let by_path: std::collections::HashMap<&str, &NumstatEntry> = counts
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect();
    files
        .into_iter()
        .map(|file| match by_path.get(file.path.as_str()) {
            Some(found) => GitFileEntry {
                added: found.added,
                removed: found.removed,
                ..file
            },
            None => file,
        })
        .collect()
}
