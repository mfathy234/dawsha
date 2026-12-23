//! What is offered while a `/command` or an `@file` is being typed.

use dawsha_core::local_path::is_local;
use std::path::Path;

const ROWS_MAX: usize = 50;
const FILES_MAX: usize = 4_000;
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

/// The files and folders under `folder` that match `query`, best first.
pub fn ranked(files: &[String], query: &str) -> Vec<Row> {
    let mut scored: Vec<(u32, usize, &String)> = files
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
            Some((score, path.len(), path))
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
