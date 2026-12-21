//! Create and move for the Files explorer: every path is checked against the checkout before the disk is touched.

use crate::entry_name::{entry_name_error, move_error, name_of, parent_of};
use dawsha_git::{fold_case, inside_root, real_path};
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const SHARING_VIOLATION: i32 = 32;
const LOCK_VIOLATION: i32 = 33;

/// The kind of an explorer entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
}

/// Why an explorer operation stopped: a refusal with the message to show, a path that is gone, or a disk error.
#[derive(Debug)]
pub enum OpError {
    Refused(String),
    Missing(String),
    Io(io::Error),
}

/// Whether a metadata entry is a symbolic link or a Windows junction (a reparse point), which the explorer never walks through.
pub fn is_link(meta: &Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn lower(text: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
}

/// A project-relative path split into parts, refusing anything that could leave the checkout or touch Git metadata.
pub fn parts_of(path: &str) -> Result<Vec<&str>, OpError> {
    let invalid = || OpError::Refused("Invalid path.".to_string());
    if path.is_empty()
        || path.contains('\0')
        || path.contains('\\')
        || path.starts_with('/')
        || Path::new(path).is_absolute()
    {
        return Err(invalid());
    }
    let parts: Vec<&str> = path.split('/').collect();
    let bad_part = parts.iter().any(|part| {
        part.is_empty() || *part == "." || *part == ".." || part.to_lowercase() == ".git"
    });
    if bad_part {
        return Err(invalid());
    }
    if cfg!(windows) && parts.iter().any(|part| part.contains(':')) {
        return Err(invalid());
    }
    Ok(parts)
}

/// The real checkout folder; refused when it is inside Git metadata.
pub fn checkout_root(folder: &str) -> Result<PathBuf, OpError> {
    let root = real_path(Path::new(folder))
        .ok_or_else(|| OpError::Io(io::Error::from(ErrorKind::NotFound)))?;
    if root
        .components()
        .any(|part| part.as_os_str().to_string_lossy().to_lowercase() == ".git")
    {
        return Err(OpError::Refused("Cannot change Git metadata.".to_string()));
    }
    Ok(root)
}

struct Walked {
    full: PathBuf,
    existing: usize,
    last_is_dir: bool,
}

/// Walks the existing components of a path, refusing a link at any of them.
fn walk_existing(root: &Path, parts: &[&str]) -> Result<Walked, OpError> {
    let mut walked = Walked {
        full: root.to_path_buf(),
        existing: 0,
        last_is_dir: true,
    };
    for part in parts {
        let next = walked.full.join(part);
        let meta = match fs::symlink_metadata(&next) {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::NotFound => break,
            Err(error) => return Err(OpError::Io(error)),
        };
        if is_link(&meta) {
            return Err(OpError::Refused(
                "Cannot go through a symbolic link.".to_string(),
            ));
        }
        walked.full = next;
        walked.existing += 1;
        walked.last_is_dir = meta.is_dir();
        if !walked.last_is_dir && walked.existing < parts.len() {
            return Err(OpError::Refused(
                "A parent of that path is a file.".to_string(),
            ));
        }
    }
    Ok(walked)
}

fn inside_checkout(root: &Path, full: &Path) -> Result<bool, OpError> {
    let real = real_path(full).ok_or_else(|| OpError::Io(io::Error::from(ErrorKind::NotFound)))?;
    Ok(inside_root(&fold_case(root), &fold_case(&real)))
}

/// An existing entry of the checkout (not the root, no links on the way) as a full path and its kind.
pub fn existing_entry(folder: &str, path: &str) -> Result<(PathBuf, EntryKind), OpError> {
    let parts = parts_of(path)?;
    let root = checkout_root(folder)?;
    let walked = walk_existing(&root, &parts)?;
    if walked.existing != parts.len() {
        return Err(OpError::Missing(format!("{path} no longer exists.")));
    }
    if !inside_checkout(&root, &walked.full)? {
        return Err(OpError::Refused(
            "That path is outside the project.".to_string(),
        ));
    }
    let kind = if walked.last_is_dir {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    Ok((walked.full, kind))
}

/// Where a new entry would go: the parent must be a real folder of the checkout and the name must be free.
fn free_slot(folder: &str, path: &str, same_entry_as: Option<&str>) -> Result<PathBuf, OpError> {
    let parts = parts_of(path)?;
    let root = checkout_root(folder)?;
    let (name, parent) = match parts.split_last() {
        Some((name, parent)) => (*name, parent),
        None => return Err(OpError::Refused("Invalid path.".to_string())),
    };
    if let Some(problem) = entry_name_error(name, &[], None) {
        return Err(OpError::Refused(problem));
    }
    let walked = walk_existing(&root, parent)?;
    if walked.existing != parent.len() || !walked.last_is_dir {
        return Err(OpError::Refused("The folder does not exist.".to_string()));
    }
    let parent_full = if parent.is_empty() {
        root.clone()
    } else {
        walked.full
    };
    if !parent.is_empty() && !inside_checkout(&root, &parent_full)? {
        return Err(OpError::Refused(
            "That path is outside the project.".to_string(),
        ));
    }
    let names = read_names(&parent_full)?;
    if let Some(clash) = names.iter().find(|entry| lower(entry) == lower(name)) {
        let case_only = same_entry_as.is_some_and(|from| {
            parent_of(from) == parent.join("/")
                && lower(name_of(from)) == lower(name)
                && clash == name_of(from)
        });
        if !case_only {
            return Err(OpError::Refused(format!("{name} already exists here.")));
        }
    }
    Ok(parent_full.join(name))
}

fn read_names(folder: &Path) -> Result<Vec<String>, OpError> {
    let entries = fs::read_dir(folder)
        .map_err(|_| OpError::Refused("The folder cannot be read.".to_string()))?;
    Ok(entries
        .filter_map(|entry| {
            entry
                .ok()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
        })
        .collect())
}

/// Creates an empty file or a folder at a project-relative path. Refuses to overwrite.
pub fn create_entry(folder: &str, path: &str, kind: EntryKind) -> Result<(), String> {
    let outcome = free_slot(folder, path, None).and_then(|target| match kind {
        EntryKind::Folder => fs::create_dir(&target).map_err(OpError::Io),
        EntryKind::File => OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map(drop)
            .map_err(OpError::Io),
    });
    outcome.map_err(|error| describe(error, "Could not create it."))
}

/// Renames or moves one entry inside the checkout. Refuses to overwrite. Both paths are project-relative.
pub fn move_entry(folder: &str, from: &str, to: &str) -> Result<(), String> {
    let outcome = move_checked(folder, from, to);
    outcome.map_err(|error| describe(error, "Could not move it."))
}

fn move_checked(folder: &str, from: &str, to: &str) -> Result<(), OpError> {
    let (source, kind) = existing_entry(folder, from)?;
    parts_of(to)?;
    if let Some(refused) = move_error(from, to, kind == EntryKind::Folder) {
        return Err(OpError::Refused(refused));
    }
    if kind == EntryKind::Folder && lower(to).starts_with(&format!("{}/", lower(from))) {
        return Err(OpError::Refused(
            "A folder cannot be moved into itself.".to_string(),
        ));
    }
    let target = free_slot(folder, to, Some(from))?;
    fs::rename(&source, &target).map_err(OpError::Io)
}

/// The message to show for a failed explorer operation.
pub fn describe(error: OpError, fallback: &str) -> String {
    match error {
        OpError::Refused(message) | OpError::Missing(message) => message,
        OpError::Io(error) => match (error.kind(), error.raw_os_error()) {
            (ErrorKind::PermissionDenied | ErrorKind::ResourceBusy, _)
            | (_, Some(SHARING_VIOLATION | LOCK_VIOLATION)) => {
                "It is in use or protected, so it cannot be changed now.".to_string()
            }
            (ErrorKind::NotFound, _) => "It no longer exists.".to_string(),
            _ => fallback.to_string(),
        },
    }
}
