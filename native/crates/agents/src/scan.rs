//! Finding resumable sessions on disk: Claude Code's `~/.claude/projects` and Codex's
//! `~/.codex/sessions`, newest first, for one project folder.

use crate::{claude, codex};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How much of a Claude session file is read from the start, and from the end.
const HEAD_BYTES: u64 = 96 * 1024;
const TAIL_BYTES: u64 = 48 * 1024;
/// How much of a Codex rollout is read to find its first line.
const META_BYTES: u64 = 64 * 1024;
/// How many files are opened at most per listing; older ones are not looked at.
const MAX_SCANNED: usize = 320;

/// Which agent a session belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
}

/// A session that can be resumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumable {
    pub agent: Agent,
    pub id: String,
    pub title: String,
    pub modified: SystemTime,
}

/// The arguments that resume `id` with the agent's own command line.
pub fn resume_args(agent: Agent, id: &str) -> Vec<String> {
    match agent {
        Agent::Claude => vec!["-r".into(), id.into()],
        Agent::Codex => vec!["resume".into(), id.into()],
    }
}

/// Claude Code's projects folder: `CLAUDE_CONFIG_DIR\projects`, else `%USERPROFILE%\.claude\projects`.
pub fn claude_projects_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".claude")))
        .map(|dir| dir.join("projects"))
}

/// Codex's home folder: `CODEX_HOME`, else `%USERPROFILE%\.codex`.
pub fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".codex")))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Claude Code sessions started in `folder`, newest first, at most `limit`. Sessions without a
/// title (nothing typed yet) are left out.
pub fn claude_sessions(projects_dir: &Path, folder: &str, limit: usize) -> Vec<Resumable> {
    let dir = projects_dir.join(claude::project_slug(folder));
    let files = newest(list_files(&dir, 0, |name| {
        claude::session_id(name).is_some()
    }));
    files
        .into_iter()
        .take(MAX_SCANNED)
        .filter_map(|(path, modified, size)| {
            let name = path.file_name()?.to_str()?;
            let id = claude::session_id(name)?;
            let head = read_range(&path, 0, HEAD_BYTES.min(size)).ok()?;
            let tail = if size > HEAD_BYTES {
                read_range(&path, size.saturating_sub(TAIL_BYTES), TAIL_BYTES).ok()?
            } else {
                String::new()
            };
            let title = claude::session_title(&head, &tail)?;
            Some(Resumable {
                agent: Agent::Claude,
                id,
                title,
                modified,
            })
        })
        .take(limit)
        .collect()
}

/// Codex sessions started in `folder`, newest first, at most `limit`. Sessions Codex ran on its
/// own (exec runs, sub-agents) are left out.
pub fn codex_sessions(home: &Path, folder: &str, limit: usize) -> Vec<Resumable> {
    let names = fs::read_to_string(home.join("session_index.jsonl"))
        .map(|text| codex::thread_names(&text))
        .unwrap_or_default();
    let files = newest(list_files(&home.join("sessions"), 3, |name| {
        codex::rollout_id(name).is_some()
    }));
    files
        .into_iter()
        .take(MAX_SCANNED)
        .filter_map(|(path, modified, size)| {
            let head = read_range(&path, 0, META_BYTES.min(size)).ok()?;
            let meta = codex::parse_meta(head.lines().next()?)?;
            if meta.headless || meta.subagent || !codex::same_folder(&meta.cwd, folder) {
                return None;
            }
            let title = names
                .get(&meta.session_id)
                .cloned()
                .unwrap_or_else(|| "Codex session".into());
            Some(Resumable {
                agent: Agent::Codex,
                id: meta.session_id,
                title,
                modified,
            })
        })
        .take(limit)
        .collect()
}

/// Files under `dir` (going `depth` folders down) whose names pass `keep`, with their modified
/// time and size; empty files are skipped.
fn list_files(
    dir: &Path,
    depth: u32,
    keep: impl Fn(&str) -> bool + Copy,
) -> Vec<(PathBuf, SystemTime, u64)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth > 0 {
            found.extend(list_files(&path, depth - 1, keep));
        } else if kind.is_file() && entry.file_name().to_str().is_some_and(keep) {
            if let Ok(meta) = entry.metadata() {
                if meta.len() > 0 {
                    found.push((
                        path,
                        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        meta.len(),
                    ));
                }
            }
        }
    }
    found
}

fn newest(mut files: Vec<(PathBuf, SystemTime, u64)>) -> Vec<(PathBuf, SystemTime, u64)> {
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files
}

/// Up to `len` bytes from `start`, as text; a character cut at either end becomes U+FFFD.
fn read_range(path: &Path, start: u64, len: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(len).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
