//! Editor tabs, pointer input, and find actions for the Files screen.

use super::{disk, editor, editor_ops, navigation};
use crate::app::{App, Msg};
use crate::files_ui::{EncodingReadRequest, FilesMsg, TabBody};
use iced::Task;

/// Handles editor tab, editing, find, and pointer messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::ActivateTab(index) => {
            if index < app.files.tabs.len() {
                let changed = app.files.active != Some(index);
                app.files.active = Some(index);
                if let Some(path) = app.files.active_path().map(str::to_string) {
                    app.files.reveal_in_tree(&path);
                }
                app.files.editor_focus = true;
                if changed {
                    clear_history(&mut app.files);
                    return Some(navigation::outline_refresh(app));
                }
            }
        }
        FilesMsg::CloseTab(index) => editor_ops::close_tab(app, index),
        FilesMsg::EditorLoaded(path, result) => match result {
            Ok(mut document) => {
                let loaded_index = app.files.tabs.iter().position(|tab| tab.path == path);
                if let Some((line, column)) = app
                    .files
                    .tabs
                    .iter()
                    .find(|tab| tab.path == path)
                    .and_then(|tab| tab.line.map(|line| (line, tab.column)))
                {
                    let offset = document.editor.buffer().offset_of(dawsha_editor::Position {
                        line: line.saturating_sub(1),
                        column: column.map_or(0, |column| column.saturating_sub(1)),
                    });
                    document
                        .editor
                        .set_selections(dawsha_editor::Selections::at(offset));
                }
                let is_active = app.files.active_path() == Some(path.as_str());
                app.files.editors.insert(path.clone(), document);
                if app.files.shell.quiet_open.as_deref() == Some(path.as_str()) {
                    app.files.shell.quiet_open = None;
                } else {
                    app.files.editor_focus = true;
                }
                if loaded_index.is_some() {
                    let outline = if is_active {
                        navigation::outline_refresh(app)
                    } else {
                        Task::none()
                    };
                    let marks = super::editor_actions::refresh(app, path);
                    return Some(Task::batch([outline, marks]));
                }
            }
            Err(error) => {
                app.files.set_tab_body(&path, TabBody::Failed(error));
                // A file deleted on this branch still has its text on main to show.
                let active = app.files.active_path() == Some(path.as_str());
                if let Some(folder) = app.files.folder.clone().filter(|_| active) {
                    let asked = path.clone();
                    return Some(crate::work::perform(
                        async move {
                            dawsha_workspace::file_against_base(&folder, &asked)
                                .is_ok_and(|read| read.deleted)
                        },
                        move |deleted| Msg::Files(FilesMsg::DeletedRead(path.clone(), deleted)),
                    ));
                }
            }
        },
        FilesMsg::DeletedRead(path, deleted) => {
            let shown = app.files.mode == crate::files_ui::FilesMode::Explorer
                && app.files.active_path() == Some(path.as_str());
            if deleted && shown {
                return Some(super::files_update(app, FilesMsg::ShowChanges(path)));
            }
        }
        FilesMsg::ReopenEncoding(encoding) => {
            let Some(path) = app.files.active_path().map(str::to_string) else {
                return Some(Task::none());
            };
            if app
                .files
                .editors
                .get(&path)
                .is_some_and(|document| document.is_dirty())
            {
                app.files.notice = Some(
                    "Save or discard changes before reopening with another encoding.".to_string(),
                );
                return Some(Task::none());
            }
            let Some(folder) = app.files.folder.clone() else {
                return Some(Task::none());
            };
            let Some(stamp) = app.files.editors.get(&path).map(|document| document.disk) else {
                return Some(Task::none());
            };
            app.files.encoding_request_number = app.files.encoding_request_number.saturating_add(1);
            let request = EncodingReadRequest {
                path: path.clone(),
                stamp,
                number: app.files.encoding_request_number,
            };
            app.files
                .encoding_requests
                .insert(path.clone(), (stamp, request.number));
            let result_path = path.clone();
            return Some(crate::work::perform(
                async move { crate::files_load::read_editor_with_encoding(&folder, &path, &encoding) },
                move |result| {
                    super::wrap(FilesMsg::EditorEncodingOpened(
                        EncodingReadRequest {
                            path: result_path,
                            stamp,
                            number: request.number,
                        },
                        result,
                    ))
                },
            ));
        }
        FilesMsg::SaveEncoding(encoding) => {
            app.files.encoding_menu_open = false;
            if let Some(document) = editor::active_document_for_editing(&mut app.files) {
                let bom =
                    encoding.starts_with("utf16") || (document.bom && encoding.starts_with("utf8"));
                // Named now, so the person learns before saving what this encoding would lose.
                match crate::file_encoding::encode_with_bom(&document.editor.text(), &encoding, bom)
                {
                    Ok(_) => {
                        document.encoding = encoding;
                        document.bom = bom;
                        document.editor.mark_unsaved();
                        app.files.notice = Some("Save to write the new encoding.".to_string());
                    }
                    Err(error) => {
                        app.files.notice = Some(format!("The encoding is unchanged: {error}"));
                    }
                }
            }
        }
        FilesMsg::EditorEncodingOpened(request, result) => {
            let path = request.path.clone();
            let Some((stamp, number)) = app.files.encoding_requests.get(&path).copied() else {
                return Some(Task::none());
            };
            if stamp != request.stamp
                || number != request.number
                || app.files.editors.get(&path).is_none_or(|document| {
                    document.disk != request.stamp || document.is_dirty() || document.read_only
                })
            {
                app.files.encoding_requests.remove(&path);
                return Some(Task::none());
            }
            app.files.encoding_requests.remove(&path);
            match result {
                Ok(document) => {
                    app.files.editors.insert(path.clone(), document);
                    app.files.notice = Some(format!("Reopened {path} using another encoding."));
                    return Some(super::editor_actions::refresh(app, path));
                }
                Err(error) => app.files.notice = Some(error),
            }
        }
        FilesMsg::SaveActive => {
            if app.files.preview_tab.as_deref() == app.files.active_path() {
                app.files.preview_tab = None;
            }
            return Some(editor_ops::save_active(app));
        }
        FilesMsg::EditorPaste(text) => {
            if let Some(document) = editor::active_document_for_editing(&mut app.files) {
                match document.editor.insert_text(&text) {
                    Ok(()) => app.files.last_editor_input = Some(std::time::Instant::now()),
                    Err(error) => {
                        app.files.notice = Some(format!("Text could not be inserted: {error}"))
                    }
                }
            }
        }
        FilesMsg::FindQuery(text) => {
            app.files.editor_focus = false;
            app.files.find_query = text;
            editor_ops::find_typed(&mut app.files);
        }
        FilesMsg::FindReplacement(text) => {
            app.files.editor_focus = false;
            app.files.find_replacement = text;
        }
        FilesMsg::FindNext => {
            if app.files.editor_modifiers.shift() {
                editor_ops::find_previous(&mut app.files);
            } else {
                editor_ops::find_next(&mut app.files);
            }
        }
        FilesMsg::FindReplace => {
            editor_ops::replace_current(&mut app.files);
            app.files.last_editor_input = Some(std::time::Instant::now());
        }
        FilesMsg::FindReplaceAll => {
            editor_ops::replace_all(&mut app.files);
            app.files.last_editor_input = Some(std::time::Instant::now());
        }
        FilesMsg::FindClose => {
            app.files.find_open = false;
            app.files.editor_focus = true;
        }
        FilesMsg::Editor(message) => return Some(super::editor_actions::update(app, message)),
        FilesMsg::EditorSaved(folder, path, sent, result) => {
            if app.files.shows_folder(Some(&folder)) {
                return Some(editor_ops::saved(app, &folder, &path, &sent, result));
            }
            let Some(shown) = app.files.borrow_folder(&folder) else {
                return Some(Task::none());
            };
            let task = editor_ops::saved(app, &folder, &path, &sent, result);
            app.files.return_folder(shown);
            return Some(task);
        }
        FilesMsg::DiskRead(folder, seen) => disk::apply(&mut app.files, &folder, seen),
        FilesMsg::DiskReview(path) => disk::review(&mut app.files, &path),
        FilesMsg::DiskChoice(choice) => return Some(disk::choose(app, choice)),
        FilesMsg::CloseChoice(choice) => return Some(editor_ops::close_choice(app, choice)),
        _ => return None,
    }
    Some(Task::none())
}

pub(super) fn clear_history(state: &mut crate::files_ui::FilesState) {
    let request_number = state.history.request_number;
    state.history = crate::files_ui::LocalHistoryState {
        request_number,
        ..crate::files_ui::LocalHistoryState::default()
    };
}
