//! Open files against the disk: reloading, the notice, and the answers to the change on disk dialog.

use super::editor::{DiskNotice, EditorDocument};
use super::{editor_ops, wrap};
use crate::app::{App, Msg};
use crate::files_load::{read_disk, read_open_files, DiskFile, DiskSeen, DiskStamp};
use crate::files_ui::{ConflictTarget, DiskChoice, DiskDialog, FilesMsg, FilesState, ScmConflict};
use iced::Task;

/// Reads every open file again, off the window thread.
pub(super) fn check(state: &FilesState) -> Task<Msg> {
    let Some(folder) = state.folder.clone() else {
        return Task::none();
    };
    let open: Vec<(String, DiskStamp)> = state
        .editors
        .iter()
        .map(|(path, document)| (path.clone(), document.disk))
        .collect();
    if open.is_empty() {
        return Task::none();
    }
    let key = folder.clone();
    crate::work::perform(async move { read_open_files(&folder, open) }, move |seen| {
        wrap(FilesMsg::DiskRead(key.clone(), seen))
    })
}

/// Follows the disk for unedited documents and raises the notice for edited ones.
pub(super) fn apply(state: &mut FilesState, folder: &str, seen: Vec<DiskSeen>) {
    if state.folder.as_deref() != Some(folder) {
        return;
    }
    for item in seen {
        let Some(document) = state.editors.get_mut(&item.path) else {
            continue;
        };
        if document.saving || document.disk != item.expected {
            continue;
        }
        match item.file {
            DiskFile::Missing => document.notice = Some(DiskNotice::Deleted),
            DiskFile::Present(bytes) if DiskStamp::of(&bytes) == document.disk => {
                document.notice = None;
            }
            DiskFile::Present(_) if document.is_dirty() => {
                document.notice = Some(DiskNotice::Changed);
            }
            DiskFile::Present(bytes) => reload(document, &bytes),
            DiskFile::Unreadable => {}
        }
    }
}

/// Replaces the document with the disk's bytes, keeping the caret where it was. Bytes that are
/// not text leave the document alone.
fn reload(document: &mut EditorDocument, bytes: &[u8]) {
    let Ok(mut next) = EditorDocument::from_bytes(bytes, &document.path) else {
        return;
    };
    let head = document.editor.selections().primary().head;
    let end = next.editor.text().chars().count();
    next.editor
        .set_selections(dawsha_editor::Selections::at(head.min(end)));
    *document = next;
}

/// Opens the dialog about what the disk holds now, if it still differs.
pub(super) fn review(state: &mut FilesState, path: &str) {
    let Some(folder) = state.folder.clone() else {
        return;
    };
    let Some(document) = state.editors.get_mut(path) else {
        return;
    };
    let seen = match read_disk(&folder, path) {
        DiskFile::Present(bytes) => Some(DiskStamp::of(&bytes)),
        DiskFile::Missing => None,
        DiskFile::Unreadable => {
            state.notice = Some("Could not read the file on disk.".to_string());
            return;
        }
    };
    if seen == Some(document.disk) {
        document.notice = None;
        return;
    }
    state.disk_dialog = Some(DiskDialog {
        path: path.to_string(),
        seen,
    });
}

pub(super) fn choose(app: &mut App, choice: DiskChoice) -> Task<Msg> {
    let Some(dialog) = app.files.disk_dialog.take() else {
        return Task::none();
    };
    match choice {
        DiskChoice::Cancel => {}
        DiskChoice::Overwrite => {
            return editor_ops::save_path(app, &dialog.path, dialog.seen);
        }
        DiskChoice::Reload => with_disk_bytes(&mut app.files, &dialog.path, |state, bytes| {
            if let Some(document) = state.editors.get_mut(&dialog.path) {
                reload(document, &bytes);
            }
        }),
        DiskChoice::Merge => with_disk_bytes(&mut app.files, &dialog.path, |state, bytes| {
            merge(state, &dialog.path, bytes);
        }),
    }
    Task::none()
}

fn with_disk_bytes(state: &mut FilesState, path: &str, act: impl FnOnce(&mut FilesState, Vec<u8>)) {
    let Some(folder) = state.folder.clone() else {
        return;
    };
    match read_disk(&folder, path) {
        DiskFile::Present(bytes) => act(state, bytes),
        _ => state.notice = Some("Could not read the file on disk.".to_string()),
    }
}

/// Shows the three-way merge of the last saved text, the buffer and the disk.
fn merge(state: &mut FilesState, path: &str, bytes: Vec<u8>) {
    let Some(document) = state.editors.get(path) else {
        return;
    };
    let Ok(theirs) = dawsha_editor::document::decode(&bytes) else {
        state.notice = Some("Can't read the file on disk to merge it.".to_string());
        return;
    };
    let base = document
        .saved_text
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let merge = dawsha_files::diff3_merge(&base, &document.editor.text(), &theirs.text);
    let resolutions = vec![None; dawsha_files::conflict_count(&merge.chunks)];
    state.scm.conflict = Some(ScmConflict {
        path: path.to_string(),
        merge,
        resolutions,
        target: ConflictTarget::Editor(bytes),
    });
}

/// Puts a resolved merge in the editor, unsaved against the disk text it was merged with.
pub(super) fn take_merge(state: &mut FilesState, path: &str, bytes: &[u8], text: String) {
    let Some(document) = state.editors.get_mut(path) else {
        return;
    };
    reload(document, bytes);
    let end = document.editor.text().chars().count();
    if document.editor.text() == text {
        return;
    }
    let change = dawsha_editor::Change {
        start: 0,
        end,
        text,
    };
    let edit = dawsha_editor::Edit::following(document.editor.selections(), vec![change]);
    if let Err(error) = document.editor.apply(edit) {
        state.notice = Some(error.to_string());
    }
}
