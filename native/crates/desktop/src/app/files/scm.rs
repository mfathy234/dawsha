//! Source control status and actions for the Files screen.

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use dawsha_git::{repo_status, run_git, RepoStatus, QUICK_TIMEOUT};
use iced::Task;

use crate::app::{App, Msg};
use crate::files_load::DiskStamp;
use crate::files_ui::{ConflictTarget, FilesMsg, ScmAction, ScmConflict, ScmDiff, ScmResult};

const REMOTE_TIMEOUT: Duration = Duration::from_secs(60);

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Applies source control messages and starts any repository work off the window thread.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Task<Msg> {
    match message {
        FilesMsg::ScmRefresh => return refresh(app, None),
        FilesMsg::ScmSelect(path) => {
            app.files.scm.selected = Some(path.clone());
            return refresh(app, Some(path));
        }
        FilesMsg::ScmMessage(message) => app.files.scm.commit_message = message,
        FilesMsg::ScmLayout => app.files.scm.inline = !app.files.scm.inline,
        FilesMsg::ScmAction(ScmAction::Discard(path)) => {
            app.files.scm.discard = Some(path);
        }
        FilesMsg::ScmDiscardConfirm(false) => app.files.scm.discard = None,
        FilesMsg::ScmDiscardConfirm(true) => {
            let Some(path) = app.files.scm.discard.take() else {
                return Task::none();
            };
            return action(app, ScmAction::Discard(path));
        }
        FilesMsg::ScmAction(operation) => return action(app, operation),
        FilesMsg::ScmReplacement(value) => {
            app.files.scm.replacement = value;
            app.files.scm.replace_preview = None;
        }
        FilesMsg::ScmReplacePreview => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            let request = app.files.search.request();
            let replacement = app.files.scm.replacement.clone();
            return Task::perform(
                async move { dawsha_files::replace_preview(&folder, request, &replacement) },
                |result| wrap(FilesMsg::ScmReplacePreviewDone(result)),
            );
        }
        FilesMsg::ScmReplacePreviewDone(result) => match result {
            Ok(preview) => app.files.scm.replace_preview = Some(preview),
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmReplaceAll => {
            let (Some(folder), Some(preview)) = (
                app.files.folder.clone(),
                app.files.scm.replace_preview.clone(),
            ) else {
                return Task::none();
            };
            app.files.scm.busy = true;
            return Task::perform(async move { apply_preview(&folder, preview) }, |result| {
                wrap(FilesMsg::ScmReplaceDone(result))
            });
        }
        FilesMsg::ScmReplaceDone(result) => {
            app.files.scm.busy = false;
            match result {
                Ok(count) => {
                    app.files.scm.notice = Some(format!("Replaced {count} files."));
                    app.files.scm.replace_preview = None;
                }
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        FilesMsg::ScmOpenConflict(path) => {
            let Some(folder) = app.files.folder.clone() else {
                return Task::none();
            };
            return Task::perform(async move { load_conflict(&folder, &path) }, |result| {
                wrap(FilesMsg::ScmConflictDone(result))
            });
        }
        FilesMsg::ScmConflictDone(result) => match result {
            Ok(conflict) => app.files.scm.conflict = Some(conflict),
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmResolveConflict(index, resolution) => {
            if let Some(conflict) = &mut app.files.scm.conflict {
                if let Some(choice) = conflict.resolutions.get_mut(index) {
                    *choice = Some(resolution);
                }
            }
        }
        FilesMsg::ScmCancelConflict => app.files.scm.conflict = None,
        FilesMsg::ScmSaveConflict => {
            let (Some(folder), Some(conflict)) =
                (app.files.folder.clone(), app.files.scm.conflict.clone())
            else {
                return Task::none();
            };
            if let ConflictTarget::Editor(bytes) = &conflict.target {
                if dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions) {
                    let text = dawsha_files::merged_text(&conflict.merge, &conflict.resolutions);
                    super::disk::take_merge(&mut app.files, &conflict.path, bytes, text);
                    app.files.scm.conflict = None;
                }
                return Task::none();
            }
            return Task::perform(async move { save_conflict(&folder, conflict) }, |result| {
                wrap(FilesMsg::ScmConflictSaved(result))
            });
        }
        FilesMsg::ScmConflictSaved(result) => match result {
            Ok(path) => {
                app.files.scm.conflict = None;
                app.files.scm.notice = Some(format!("Saved {path}."));
                return refresh(app, None);
            }
            Err(error) => app.files.scm.notice = Some(error),
        },
        FilesMsg::ScmDone(result) => {
            app.files.scm.busy = false;
            match result {
                Ok(result) => {
                    app.files.scm.status = Some(result.status);
                    app.files.scm.diff = result.diff;
                    app.files.scm.notice = result.notice;
                }
                Err(error) => app.files.scm.notice = Some(error),
            }
        }
        _ => return Task::none(),
    }
    Task::none()
}

fn byte_at_utf16(text: &str, units: usize) -> Option<usize> {
    if units == 0 {
        return Some(0);
    }
    let mut consumed = 0usize;
    for (byte, character) in text.char_indices() {
        if consumed == units {
            return Some(byte);
        }
        consumed = consumed.checked_add(character.len_utf16())?;
        if consumed > units {
            return None;
        }
    }
    (consumed == units).then_some(text.len())
}

/// Applies a preview only while every file still has its preview-time modification date.
pub fn apply_preview(folder: &str, preview: dawsha_files::ReplacePreview) -> Result<usize, String> {
    for file in &preview.files {
        let mut text = file.original.clone();
        let segments: Vec<&str> = file.original.split_inclusive('\n').collect();
        let mut edits = file.edits.clone();
        edits.sort_by(|left, right| {
            right
                .line
                .cmp(&left.line)
                .then(right.column.cmp(&left.column))
        });
        for edit in edits {
            if edit.line != edit.end_line || edit.line == 0 {
                return Err(format!("Could not apply replacements in {}.", file.path));
            }
            let Some(segment) = segments.get(edit.line - 1).copied() else {
                return Err(format!("Could not apply replacements in {}.", file.path));
            };
            let content = segment
                .strip_suffix('\n')
                .unwrap_or(segment)
                .strip_suffix('\r')
                .unwrap_or(segment.strip_suffix('\n').unwrap_or(segment));
            let line_start: usize = segments
                .iter()
                .take(edit.line - 1)
                .map(|line| line.len())
                .sum();
            let Some(start) = byte_at_utf16(content, edit.column.saturating_sub(1)) else {
                return Err(format!("Could not apply replacements in {}.", file.path));
            };
            let Some(end) = byte_at_utf16(content, edit.end_column.saturating_sub(1)) else {
                return Err(format!("Could not apply replacements in {}.", file.path));
            };
            let start = line_start + start;
            let end = line_start + end;
            if start > end || end > text.len() {
                return Err(format!("Could not apply replacements in {}.", file.path));
            }
            text.replace_range(start..end, &edit.new_text);
        }
        dawsha_workspace::write_project_file(folder, &file.path, &text, file.expected_mtime)
            .map_err(|error| error.message)?;
    }
    Ok(preview.files.len())
}

fn refresh(app: &mut App, selected: Option<String>) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.scm.busy = true;
    Task::perform(
        async move { read_status(&folder, selected.as_deref(), None) },
        |result| wrap(FilesMsg::ScmDone(result)),
    )
}

fn action(app: &mut App, action: ScmAction) -> Task<Msg> {
    if app.files.scm.busy {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let selected = app.files.scm.selected.clone();
    let message = app.files.scm.commit_message.clone();
    app.files.scm.busy = true;
    Task::perform(
        async move {
            let notice = run_action(&folder, action, &message)?;
            read_status(&folder, selected.as_deref(), notice)
        },
        |result| wrap(FilesMsg::ScmDone(result)),
    )
}

fn read_status(
    folder: &str,
    selected: Option<&str>,
    notice: Option<String>,
) -> Result<ScmResult, String> {
    let status = repo_status(folder)?;
    let diff = selected.and_then(|path| file_diff(&status, path).ok());
    Ok(ScmResult {
        status,
        diff,
        notice,
    })
}

/// Reads Git's base, current, and incoming index stages and builds the merge shown by Files.
pub fn load_conflict(folder: &str, path: &str) -> Result<ScmConflict, String> {
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let read_stage = |stage: &str| -> Result<String, String> {
        let reference = format!(":{stage}:{path}");
        run_git(Path::new(&root), &["show", &reference], QUICK_TIMEOUT)
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .map_err(|_| format!("Could not read the conflict versions for {path}."))
    };
    let merge = dawsha_files::diff3_merge(&read_stage("1")?, &read_stage("2")?, &read_stage("3")?);
    let resolutions = vec![None; dawsha_files::conflict_count(&merge.chunks)];
    Ok(ScmConflict {
        path: path.to_string(),
        merge,
        resolutions,
        target: ConflictTarget::Working(working_stamp(folder, path)),
    })
}

/// Saves a fully resolved conflict through the workspace's guarded project file writer.
pub fn save_conflict(folder: &str, conflict: ScmConflict) -> Result<String, String> {
    if !dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions) {
        return Err("Choose a version for every conflict before saving.".to_string());
    }
    if conflict.target != ConflictTarget::Working(working_stamp(folder, &conflict.path)) {
        return Err(format!(
            "{} changed on disk. Nothing was saved. Open the conflict again.",
            conflict.path
        ));
    }
    let path = Path::new(folder).join(&conflict.path);
    let metadata = std::fs::metadata(&path).map_err(|_| {
        format!(
            "Could not save {}. The file may have changed.",
            conflict.path
        )
    })?;
    let mtime = metadata
        .modified()
        .and_then(|time| {
            time.duration_since(UNIX_EPOCH)
                .map_err(std::io::Error::other)
        })
        .map_err(|_| {
            format!(
                "Could not save {}. The file may have changed.",
                conflict.path
            )
        })?
        .as_secs_f64()
        * 1000.0;
    let text = dawsha_files::merged_text(&conflict.merge, &conflict.resolutions);
    dawsha_workspace::write_project_file(folder, &conflict.path, &text, mtime)
        .map_err(|error| error.message)?;
    Ok(conflict.path)
}

fn working_stamp(folder: &str, path: &str) -> Option<DiskStamp> {
    std::fs::read(Path::new(folder).join(path))
        .ok()
        .map(|bytes| DiskStamp::of(&bytes))
}

fn file_diff(status: &RepoStatus, path: &str) -> Result<ScmDiff, String> {
    let root = Path::new(&status.root);
    let base = run_git(root, &["show", &format!("HEAD:{path}")], QUICK_TIMEOUT)
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let current = std::fs::read_to_string(root.join(path))
        .map_err(|_| format!("Could not read {path} for its diff."))?;
    Ok(ScmDiff { base, current })
}

/// Runs a Git source control action using literal paths and a direct commit message argument.
pub fn run_action(
    folder: &str,
    action: ScmAction,
    message: &str,
) -> Result<Option<String>, String> {
    let root = dawsha_git::repo_root(folder)
        .ok_or_else(|| "This folder is not a git repository.".to_string())?;
    let root = Path::new(&root);
    match action {
        ScmAction::Stage(path) => run_git(root, &["add", "--", &path], QUICK_TIMEOUT)
            .map(|_| Some(format!("Staged {path}."))),
        ScmAction::Unstage(path) => run_git(root, &["reset", "-q", "--", &path], QUICK_TIMEOUT)
            .map(|_| Some(format!("Unstaged {path}."))),
        ScmAction::StageAll => run_git(root, &["add", "-A"], QUICK_TIMEOUT)
            .map(|_| Some("Staged all changes.".to_string())),
        ScmAction::UnstageAll => run_git(root, &["reset", "-q"], QUICK_TIMEOUT)
            .map(|_| Some("Unstaged all changes.".to_string())),
        ScmAction::Discard(path) => {
            let status = repo_status(folder)?;
            let untracked = status
                .info
                .files
                .iter()
                .any(|file| file.path == path && file.untracked);
            if untracked {
                run_git(root, &["clean", "-f", "--", &path], QUICK_TIMEOUT)?;
            } else {
                run_git(root, &["restore", "--worktree", "--", &path], QUICK_TIMEOUT)?;
            }
            Ok(Some(format!("Discarded {path}.")))
        }
        ScmAction::Commit => {
            if message.trim().is_empty() {
                return Err("Enter a commit message.".to_string());
            }
            run_git(root, &["commit", "-m", message], QUICK_TIMEOUT)?;
            Ok(Some("Changes committed.".to_string()))
        }
        ScmAction::Push => {
            run_git(root, &["push"], REMOTE_TIMEOUT).map(|_| Some("Changes pushed.".to_string()))
        }
        ScmAction::Pull => run_git(root, &["pull", "--ff-only"], REMOTE_TIMEOUT)
            .map(|_| Some("Changes pulled.".to_string())),
    }
}
