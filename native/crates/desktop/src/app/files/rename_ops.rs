//! Symbol rename preview and apply actions for the Files editor.

use super::{nav, nav_rename};
use crate::app::Msg;
use crate::files_ui::FilesState;
use iced::Task;
use std::sync::atomic::Ordering;

pub(super) fn start_symbol_rename(state: &mut FilesState) {
    let Some((path, document)) = state
        .active_path()
        .and_then(|path| state.editors.get(path).map(|doc| (path.to_string(), doc)))
        .filter(|(_, document)| !document.read_only)
    else {
        return;
    };
    let Some((name, _, _)) = nav::identifier_at(
        &document.editor.text(),
        document.editor.selections().primary().head,
    ) else {
        state.notice = Some("Put the cursor on a name first, then press F2.".to_string());
        return;
    };
    state.nav_rename = Some(nav_rename::RenamePreview {
        title: None,
        old_name: name.clone(),
        new_name: name,
        files: None,
        error: Some(format!(
            "Previewing rename in {path} will show every changed file."
        )),
    });
}

pub(super) fn preview_symbol_rename(state: &mut FilesState) {
    let Some(folder) = state.folder.clone() else {
        return;
    };
    let Some(rename) = state.nav_rename.as_ref() else {
        return;
    };
    let new_name = rename.new_name.trim().to_string();
    let old_name = rename.old_name.clone();
    let Some(index) = state.active else { return };
    let Some(tab) = state.tabs.get(index) else {
        return;
    };
    let Some(document) = state.editors.get(&tab.path) else {
        return;
    };
    let path = tab.path.clone();
    let text = document.editor.text();
    let Some((_, line, column)) =
        nav::identifier_at(&text, document.editor.selections().primary().head)
    else {
        if let Some(rename) = &mut state.nav_rename {
            rename.files = None;
            rename.error =
                Some("Put the cursor on a name before previewing the rename.".to_string());
        }
        return;
    };
    if new_name == old_name || !valid_identifier(&new_name) {
        if let Some(rename) = &mut state.nav_rename {
            rename.error = Some(
                "Enter a different identifier made of letters, digits and underscores.".to_string(),
            );
            rename.files = None;
        }
        return;
    }
    let result = nav::rename(
        &folder,
        &path,
        &text,
        dawsha_lsp::nav_client::NavPosition { line, column },
        &new_name,
    )
    .and_then(|groups| {
        nav_rename::preview_files(&folder, &groups, |project_path| {
            if let Some(document) = state.editors.get(project_path) {
                Ok(document.editor.text())
            } else {
                nav_rename::read_project_file(&folder, project_path)
            }
        })
    });
    if let Some(rename) = &mut state.nav_rename {
        match result {
            Ok(files) => {
                rename.new_name = new_name;
                rename.files = Some(files);
                rename.error = None;
            }
            Err(error) => {
                rename.files = None;
                rename.error = Some(error);
            }
        }
    }
}

pub(super) fn apply_symbol_rename(state: &mut FilesState) -> Task<Msg> {
    if state
        .active_path()
        .and_then(|path| state.editors.get(path))
        .is_some_and(|document| document.read_only)
    {
        state.notice = Some("This large file is read-only.".to_string());
        return Task::none();
    }
    let Some(folder) = state.folder.clone() else {
        return Task::none();
    };
    let Some(files) = state
        .nav_rename
        .as_ref()
        .and_then(|rename| rename.files.clone())
    else {
        return Task::none();
    };
    let mut external = Vec::new();
    for file in &files {
        if let Some(document) = state.editors.get(&file.path) {
            if document.editor.text() != file.original {
                state.notice = Some(
                    "An open file changed after preview. Preview the rename again.".to_string(),
                );
                return Task::none();
            }
            continue;
        }
        let (full, kind) = match dawsha_files::existing_entry(&folder, &file.path) {
            Ok(value) => value,
            Err(error) => {
                state.notice = Some(dawsha_files::describe(error, "Could not apply the rename."));
                return Task::none();
            }
        };
        if kind != dawsha_files::EntryKind::File {
            state.notice = Some("A rename target is not a file.".to_string());
            return Task::none();
        }
        let original_bytes = match std::fs::read(&full) {
            Ok(bytes) => bytes,
            Err(_) => {
                state.notice = Some("Could not read a rename file.".to_string());
                return Task::none();
            }
        };
        let original = match String::from_utf8(original_bytes.clone()) {
            Ok(text) => text,
            Err(_) => {
                state.notice = Some("A rename file is not UTF-8 text.".to_string());
                return Task::none();
            }
        };
        if original != file.original {
            state.notice =
                Some("A file changed after preview. Preview the rename again.".to_string());
            return Task::none();
        }
        let rules = dawsha_files::editor_config(&folder, &file.path);
        external.push((
            full,
            dawsha_files::save_with_rules(&file.text, &original, &rules),
            original_bytes,
        ));
    }
    let mut prepared = Vec::new();
    for file in &files {
        if let Some(document) = state.editors.get(&file.path) {
            let mut editor = document.editor.clone();
            let end = editor.text().chars().count();
            let change = dawsha_editor::Change {
                start: 0,
                end,
                text: file.text.clone(),
            };
            let edit = dawsha_editor::Edit::following(editor.selections(), vec![change]);
            if let Err(error) = editor.apply(edit) {
                state.notice = Some(error.to_string());
                return Task::none();
            }
            prepared.push((file.path.clone(), editor));
        }
    }
    let mut written: Vec<(std::path::PathBuf, Vec<u8>)> = Vec::new();
    for (full, output, original) in external {
        if std::fs::write(&full, output).is_err() {
            let failed_target_restore = std::fs::write(&full, &original).is_err();
            let rollback_failed = written
                .into_iter()
                .fold(failed_target_restore, |failed, (path, previous)| {
                    std::fs::write(path, previous).is_err() || failed
                });
            state.notice = Some(if rollback_failed {
                "The rename failed and a changed file could not be restored.".to_string()
            } else {
                "Could not apply the rename. No files were changed.".to_string()
            });
            return Task::none();
        }
        written.push((full, original));
    }
    for (path, editor) in prepared {
        if let Some(document) = state.editors.get_mut(&path) {
            document.editor = editor;
        }
    }
    let done = state
        .nav_rename
        .take()
        .and_then(|rename| rename.title)
        .map_or("Rename", |_| "Quick fix");
    state.notice = Some(format!(
        "{done} applied. Open files show the edits as unsaved changes."
    ));
    state.changed.store(true, Ordering::SeqCst);
    Task::none()
}

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first == '$' || first.is_alphabetic())
        && chars
            .all(|character| character == '_' || character == '$' || character.is_alphanumeric())
}
