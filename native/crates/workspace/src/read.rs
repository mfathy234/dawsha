//! Reads a project file as text: whole when it is small enough, or only its first part when it is too big to edit.

use crate::fsutil::{decode_text, mtime_ms};
use crate::resolve::{resolve_project_file, ResolvedFile};
use std::fs::{self, File};
use std::io::Read;

/// The most text a file read returns in full; a bigger file is only shown as a read-only head.
pub const MAX_READ_BYTES: u64 = 1024 * 1024;
/// The biggest file that opens whole for editing and saving.
pub const MAX_EDIT_BYTES: u64 = 5 * 1024 * 1024;
const HEAD_BYTES: u64 = 2 * 1024 * 1024;

/// Why a file's text is not returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    Large,
    Binary,
    Encoding,
}

/// A file's text (None when it is not shown) with the size and modification time the renderer needs to save it back.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectText {
    pub text: Option<String>,
    pub reason: Option<Unreadable>,
    pub size: u64,
    pub mtime_ms: f64,
    pub read_only: bool,
    pub truncated: bool,
}

impl ProjectText {
    fn unreadable(reason: Unreadable, size: u64, mtime_ms: f64) -> Self {
        Self {
            text: None,
            reason: Some(reason),
            size,
            mtime_ms,
            read_only: false,
            truncated: false,
        }
    }
}

fn no_longer(rel: &str) -> String {
    format!("{rel} no longer exists.")
}

pub(crate) fn read_resolved(target: &ResolvedFile) -> Result<ProjectText, String> {
    let info = fs::metadata(&target.full).map_err(|_| no_longer(&target.rel))?;
    if !info.is_file() {
        return Err(format!("{} is not a file.", target.rel));
    }
    let (size, mtime) = (info.len(), mtime_ms(&info));
    if size > MAX_EDIT_BYTES {
        return Ok(ProjectText::unreadable(Unreadable::Large, size, mtime));
    }
    let bytes = fs::read(&target.full).map_err(|_| no_longer(&target.rel))?;
    Ok(match decode_text(&bytes) {
        Ok(text) => ProjectText {
            text: Some(text),
            reason: None,
            size,
            mtime_ms: mtime,
            read_only: info.permissions().readonly(),
            truncated: false,
        },
        Err(reason) => ProjectText::unreadable(reason, size, mtime),
    })
}

/// One project file as text, refusing paths outside the project, binary files and files over the edit cap.
pub fn read_project_file(folder: &str, path: &str) -> Result<ProjectText, String> {
    let target = resolve_project_file(folder, path).map_err(|error| error.message)?;
    read_resolved(&target)
}

/// The first part of a file that is too big to open whole, as a read-only text cut at its last line break.
pub fn read_project_head(folder: &str, path: &str) -> Result<ProjectText, String> {
    let target = resolve_project_file(folder, path).map_err(|error| error.message)?;
    let failed = |error: std::io::Error| format!("Could not read {}: {error}", target.rel);
    let file = File::open(&target.full).map_err(failed)?;
    let info = file.metadata().map_err(failed)?;
    if !info.is_file() {
        return Err(format!("{} is not a file.", target.rel));
    }
    let mut head = Vec::new();
    file.take(HEAD_BYTES)
        .read_to_end(&mut head)
        .map_err(failed)?;
    let (size, mtime) = (info.len(), mtime_ms(&info));
    if head.contains(&0) {
        return Ok(ProjectText::unreadable(Unreadable::Binary, size, mtime));
    }
    let whole = match head.iter().rposition(|&byte| byte == b'\n') {
        Some(index) if index > 0 => &head[..=index],
        _ => &head[..],
    };
    Ok(ProjectText {
        text: Some(String::from_utf8_lossy(whole).into_owned()),
        reason: None,
        size,
        mtime_ms: mtime,
        read_only: true,
        truncated: true,
    })
}
