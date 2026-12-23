//! What is offered while a `/command` or an `@file` is being typed.

use dawsha_core::local_path::is_local;
use std::collections::HashSet;
use std::io::Read as _;
use std::path::Path;
use std::process::{Command, Stdio};

const ROWS_MAX: usize = 50;
const FILES_MAX: usize = 4_000;
const GIT_OUTPUT_MAX: u64 = 4 * 1024 * 1024;
const RECENT_BONUS: u32 = 30;
const CHANGED_BONUS: u32 = 15;
const SKIPPED: [&str; 6] = [".git", "node_modules", "target", "dist", "out", "release"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Command,
    File,
}

/// The word being completed, as byte offsets into the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
    pub query: String,
}

/// What choosing a row does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowAction {
    /// Writes this in place of the word.
    Insert(String),
    /// Writes the saved prompt with this id in place of the word.
    Saved(String),
    /// Opens the box that saves the rest of the message as a prompt.
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The heading above this row, when it starts a part of the list.
    pub group: Option<&'static str>,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub action: RowAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Complete {
    pub token: Token,
    pub rows: Vec<Row>,
    pub selected: usize,
}

/// The `/command` at the start of the draft, or the `@file` word the cursor is in.
pub fn completion_token(value: &str, caret: usize) -> Option<Token> {
    let before = value.get(..caret)?;
    let start = before.rfind([' ', '\n', '\t']).map_or(0, |at| at + 1);
    let word = &before[start..];
    let end = value[caret..]
        .find(char::is_whitespace)
        .map_or(value.len(), |at| caret + at);
    let (kind, query) = if start == 0 && word.starts_with('/') && !word[1..].contains('/') {
        (TokenKind::Command, &word[1..])
    } else {
        (TokenKind::File, word.strip_prefix('@')?)
    };
    Some(Token {
        kind,
        start,
        end,
        query: query.to_string(),
    })
}

/// The files and folders offered after `@`, and which of them git reports as changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub files: Vec<String>,
    pub changed: HashSet<String>,
}

/// The files and folders that match `query`, best first; recent and changed ones lead their group.
pub fn ranked(listing: &Listing, query: &str, recent: &HashSet<String>) -> Vec<Row> {
    let bonus = |path: &String| {
        let recent = if recent.contains(path) {
            RECENT_BONUS
        } else {
            0
        };
        let changed = if listing.changed.contains(path) {
            CHANGED_BONUS
        } else {
            0
        };
        recent + changed
    };
    let mut scored: Vec<(u32, usize, &String)> = listing
        .files
        .iter()
        .filter_map(|path| {
            let name = path
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(path);
            let score = crate::chat::fuzzy_score(query, name)
                .map(|score| score + 1_000)
                .or_else(|| crate::chat::fuzzy_score(query, path))?;
            Some((score + bonus(path), path.len(), path))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
    scored
        .into_iter()
        .take(ROWS_MAX)
        .map(|(_, _, path)| file_row(path))
        .collect()
}

fn file_row(path: &str) -> Row {
    let folder = path.ends_with('/');
    let bare = path.trim_end_matches('/');
    let (parent, name) = bare.rsplit_once('/').unwrap_or(("", bare));
    let insert = if folder {
        format!("@{path}")
    } else {
        format!("@{path} ")
    };
    Row {
        group: None,
        name: if folder {
            format!("{name}/")
        } else {
            name.to_string()
        },
        description: parent.to_string(),
        kind: String::new(),
        action: RowAction::Insert(insert),
    }
}

/// The folder's files as git sees them, so ignored ones stay out; without git, a plain walk.
pub fn list_files(folder: &str) -> Listing {
    if !is_local(Path::new(folder)) {
        return Listing::default();
    }
    let Some(tracked) = git(
        folder,
        &["ls-files", "-z", "-c", "-o", "--exclude-standard"],
    ) else {
        return Listing {
            files: walk_files(folder),
            changed: HashSet::new(),
        };
    };
    let mut changed: HashSet<String> = HashSet::new();
    let edited = ["ls-files", "-z", "-m", "-o", "--exclude-standard"];
    let staged = ["diff", "--cached", "--name-only", "-z", "--relative"];
    for args in [&edited[..], &staged[..]] {
        changed.extend(git(folder, args).into_iter().flatten());
    }
    Listing {
        files: with_folders(tracked, &changed),
        changed,
    }
}

/// The changed files first, then the rest, with each of their folders, up to the cap.
fn with_folders(mut tracked: Vec<String>, changed: &HashSet<String>) -> Vec<String> {
    tracked.sort_by_key(|path| (!changed.contains(path), path.clone()));
    tracked.dedup();
    tracked.truncate(FILES_MAX);
    let mut folders = std::collections::BTreeSet::new();
    for path in &tracked {
        for (at, _) in path.match_indices('/') {
            folders.insert(path[..=at].to_string());
        }
    }
    tracked.extend(folders);
    tracked
}

fn git(folder: &str, args: &[&str]) -> Option<Vec<String>> {
    dawsha_git::check_local(std::path::Path::new(folder)).ok()?;
    let mut command = Command::new("git");
    command
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
        .arg(folder)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().ok()?;
    let mut output = Vec::new();
    let read = child
        .stdout
        .take()?
        .take(GIT_OUTPUT_MAX)
        .read_to_end(&mut output);
    if output.len() as u64 >= GIT_OUTPUT_MAX {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    let complete = output.len() as u64 >= GIT_OUTPUT_MAX || status.success();
    (read.is_ok() && complete).then(|| {
        output
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect()
    })
}

/// The project's files and folders, relative and `/`-separated. Network folders are not read.
pub fn walk_files(folder: &str) -> Vec<String> {
    let root = Path::new(folder);
    let mut found = Vec::new();
    if !is_local(root) {
        return found;
    }
    let mut queue = std::collections::VecDeque::from([root.to_path_buf()]);
    while let Some(dir) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if found.len() >= FILES_MAX {
                return found;
            }
            let (Ok(kind), path) = (entry.file_type(), entry.path()) else {
                continue;
            };
            let name = entry.file_name();
            if kind.is_symlink() || SKIPPED.iter().any(|skip| name == *skip) {
                continue;
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let relative = relative.to_string_lossy().replace('\\', "/");
            if kind.is_dir() {
                found.push(format!("{relative}/"));
                queue.push_back(path);
            } else {
                found.push(relative);
            }
        }
    }
    found
}
