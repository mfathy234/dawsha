//! Writes a replace-in-files preview: everything is checked first, the old texts go to Local History,
//! and each file is swapped in whole. Nothing is written when one target is unsaved or has changed.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dawsha_files::{HistorySource, HistoryStore, PreviewFile, RecordOptions, ReplacePreview};

struct Planned {
    path: String,
    full: PathBuf,
    before: String,
    after: String,
}

/// Applies a preview with no open editors and no Local History.
pub fn apply_preview(folder: &str, preview: ReplacePreview) -> Result<usize, String> {
    apply_checked(folder, preview, &[], None)
}

/// Applies a preview. `unsaved` holds the project paths of editor tabs with changes not on disk.
pub fn apply_checked(
    folder: &str,
    preview: ReplacePreview,
    unsaved: &[String],
    history: Option<&HistoryStore>,
) -> Result<usize, String> {
    if preview.truncated {
        return Err("Narrow the search before replacing all matching files.".to_string());
    }
    let blocked = unsaved_targets(&preview, unsaved);
    if !blocked.is_empty() {
        return Err(format!(
            "Save or close the unsaved edits in {} first. No files were changed.",
            blocked.join(", ")
        ));
    }
    let repo = dawsha_git::repo_root(folder);
    let _lock = match &repo {
        Some(root) => Some(
            dawsha_workspace::try_lock_repo(root)
                .ok_or_else(|| dawsha_workspace::REPO_BUSY.to_string())?,
        ),
        None => None,
    };
    let planned = preview
        .files
        .iter()
        .map(|file| plan(folder, file))
        .collect::<Vec<_>>();
    let changed = planned
        .iter()
        .zip(&preview.files)
        .filter(|(plan, _)| plan.is_err())
        .map(|(_, file)| file.path.as_str())
        .collect::<Vec<_>>();
    if !changed.is_empty() {
        return Err(format!(
            "{} changed since the search. No files were changed. Preview again.",
            changed.join(", ")
        ));
    }
    let planned = planned.into_iter().collect::<Result<Vec<_>, _>>()?;
    if let Some(store) = history {
        for plan in &planned {
            store.record(
                folder,
                &plan.path,
                &plan.before,
                RecordOptions {
                    source: HistorySource::You,
                    by: None,
                    label: Some("Before replace in files".to_string()),
                    at: None,
                },
            );
        }
        store.flush().map_err(|error| {
            format!("Could not keep the old text, so nothing was changed: {error}")
        })?;
    }
    for (index, plan) in planned.iter().enumerate() {
        if let Err(error) = swap(&plan.full, &plan.before, &plan.after) {
            let stuck = planned[..index]
                .iter()
                .filter(|done| swap(&done.full, &done.after, &done.before).is_err())
                .map(|done| done.path.as_str())
                .collect::<Vec<_>>();
            return Err(if stuck.is_empty() {
                format!(
                    "Could not save {}: {error}. No files were changed.",
                    plan.path
                )
            } else {
                format!(
                    "Could not save {}: {error}. {} could not be put back; Local History has the old text.",
                    plan.path,
                    stuck.join(", ")
                )
            });
        }
    }
    Ok(planned.len())
}

/// The preview's files that have unsaved editor changes.
pub fn unsaved_targets(preview: &ReplacePreview, unsaved: &[String]) -> Vec<String> {
    let key = |path: &str| {
        let path = path.replace('\\', "/");
        if cfg!(windows) {
            path.to_lowercase()
        } else {
            path
        }
    };
    preview
        .files
        .iter()
        .filter(|file| unsaved.iter().any(|path| key(path) == key(&file.path)))
        .map(|file| file.path.clone())
        .collect()
}

fn plan(folder: &str, file: &PreviewFile) -> Result<Planned, String> {
    let changed = || format!("{} changed since the search.", file.path);
    let read = dawsha_workspace::read_project_file(folder, &file.path).map_err(|_| changed())?;
    if read.mtime_ms != file.expected_mtime || read.text.as_deref() != Some(&file.original) {
        return Err(changed());
    }
    let target =
        dawsha_workspace::resolve_project_file(folder, &file.path).map_err(|_| changed())?;
    Ok(Planned {
        path: file.path.clone(),
        full: target.full,
        before: file.original.clone(),
        after: replaced(file)?,
    })
}

/// The file's text with the preview's edits made, last first so earlier ranges keep their place.
pub fn replaced(file: &PreviewFile) -> Result<String, String> {
    let failed = || format!("Could not apply replacements in {}.", file.path);
    let mut starts = vec![0];
    let bytes = file.original.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' || (*byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
            starts.push(index + 1);
        }
    }
    let mut text = file.original.clone();
    let mut edits = file.edits.iter().collect::<Vec<_>>();
    edits.sort_by_key(|edit| std::cmp::Reverse((edit.line, edit.column)));
    for edit in edits {
        if edit.line != edit.end_line || edit.line == 0 {
            return Err(failed());
        }
        let from = *starts.get(edit.line - 1).ok_or_else(failed)?;
        let line = file.original[from..]
            .split(['\r', '\n'])
            .next()
            .unwrap_or_default();
        let start = byte_at(line, edit.column).ok_or_else(failed)?;
        let end = byte_at(line, edit.end_column).ok_or_else(failed)?;
        if start > end || from + end > text.len() {
            return Err(failed());
        }
        text.replace_range(from + start..from + end, &edit.new_text);
    }
    Ok(text)
}

/// The lines an edit list changes: line number, the text now and the text after.
pub fn changed_lines(file: &PreviewFile, most: usize) -> Vec<(usize, String, String)> {
    let before = file.original.lines().collect::<Vec<_>>();
    let mut lines = file.edits.iter().map(|edit| edit.line).collect::<Vec<_>>();
    lines.dedup();
    lines
        .into_iter()
        .take(most)
        .filter_map(|line| {
            let now = before.get(line.checked_sub(1)?)?.to_string();
            let only = PreviewFile {
                original: now.clone(),
                edits: file
                    .edits
                    .iter()
                    .filter(|edit| edit.line == line)
                    .map(|edit| dawsha_files::TextEdit {
                        line: 1,
                        end_line: 1,
                        ..edit.clone()
                    })
                    .collect(),
                ..file.clone()
            };
            let after = replaced(&only).ok()?.replace(['\r', '\n'], " ");
            Some((line, now, after))
        })
        .collect()
}

/// The byte where the 1-based UTF-16 `column` of a line starts.
fn byte_at(line: &str, column: usize) -> Option<usize> {
    let units = column.checked_sub(1)?;
    let mut seen = 0;
    for (byte, character) in line.char_indices() {
        if seen == units {
            return Some(byte);
        }
        seen += character.len_utf16();
    }
    (seen == units).then_some(line.len())
}

/// Puts `after` in place of a file that still holds `before`, through a new sibling and a rename.
fn swap(full: &Path, before: &str, after: &str) -> Result<(), String> {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let text = |error: std::io::Error| error.to_string();
    let permissions = std::fs::metadata(full).map_err(text)?.permissions();
    if permissions.readonly() {
        return Err("the file is read-only".to_string());
    }
    let name = full.file_name().unwrap_or_default().to_string_lossy();
    let temporary = full.with_file_name(format!(
        ".{name}.{}-{}.dawsha-tmp",
        std::process::id(),
        NUMBER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(text)?;
    let result = file
        .write_all(after.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::set_permissions(&temporary, permissions))
        .map_err(text)
        .and_then(|()| {
            drop(file);
            if std::fs::read(full).map_err(text)? != before.as_bytes() {
                return Err("it changed while saving".to_string());
            }
            std::fs::rename(&temporary, full).map_err(text)
        });
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
