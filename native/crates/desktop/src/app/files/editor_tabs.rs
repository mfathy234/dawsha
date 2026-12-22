//! Editor tabs, pointer input, and find actions for the Files screen.

use super::{disk, editor, editor_ops, navigation};
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, TabBody};
use iced::Task;

/// Handles editor tab, editing, find, and pointer messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::ActivateTab(index) => {
            if index < app.files.tabs.len() {
                app.files.active = Some(index);
                app.files.editor_focus = true;
            }
        }
        FilesMsg::CloseTab(index) => editor_ops::close_tab(app, index),
        FilesMsg::EditorLoaded(path, result) => match result {
            Ok(mut document) => {
                let loaded_index = app.files.tabs.iter().position(|tab| tab.path == path);
                if let Some(line) = app
                    .files
                    .tabs
                    .iter()
                    .find(|tab| tab.path == path)
                    .and_then(|tab| tab.line)
                {
                    let offset = document.editor.buffer().offset_of(dawsha_editor::Position {
                        line: line.saturating_sub(1),
                        column: 0,
                    });
                    document
                        .editor
                        .set_selections(dawsha_editor::Selections::at(offset));
                }
                app.files.editors.insert(path, document);
                app.files.editor_focus = true;
                if let Some(index) = loaded_index {
                    return Some(scroll_to_line(&app.files, index));
                }
            }
            Err(error) => app.files.set_tab_body(&path, TabBody::Failed(error)),
        },
        FilesMsg::SaveActive => return Some(editor_ops::save_active(app)),
        FilesMsg::EditorPaste(text) => {
            if let Some(document) = editor::active_document_mut(&mut app.files) {
                let _ = document.editor.insert_text(&text);
            }
        }
        FilesMsg::FindQuery(text) => app.files.find_query = text,
        FilesMsg::FindReplacement(text) => app.files.find_replacement = text,
        FilesMsg::FindNext => editor_ops::find_next(&mut app.files),
        FilesMsg::FindReplace => editor_ops::replace_current(&mut app.files),
        FilesMsg::FindReplaceAll => editor_ops::replace_all(&mut app.files),
        FilesMsg::FindClose => app.files.find_open = false,
        FilesMsg::EditorPointerMoved(point) => {
            editor_ops::pointer_moved(app, point);
            let Some(index) = app.files.active else {
                return Some(Task::none());
            };
            let Some(tab) = app.files.tabs.get(index) else {
                return Some(Task::none());
            };
            let Some(document) = app.files.editors.get(&tab.path) else {
                return Some(Task::none());
            };
            let offset = editor::map_pointer_offset(
                document.editor.buffer(),
                point,
                app.settings.font_size,
                app.files.editor_scroll_offset,
            );
            app.files.nav_hover_due = Some((tab.path.clone(), offset, std::time::Instant::now()));
            app.files.nav_hover = None;
        }
        FilesMsg::EditorPointerPressed => {
            if editor_ops::pointer_pressed(app) {
                return Some(navigation::navigation_go(
                    app,
                    dawsha_lsp::nav_client::NavQuery::Definition,
                ));
            }
        }
        FilesMsg::EditorPointerReleased => app.files.editor_drag_anchor = None,
        FilesMsg::EditorScrolled(offset, height) => {
            app.files.editor_scroll_offset = offset.max(0.0);
            app.files.editor_viewport_height = height.max(0.0);
        }
        FilesMsg::EditorSaved(folder, path, sent, result) => {
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                return Some(editor_ops::saved(app, &folder, &path, &sent, result));
            }
            if let Some(hidden) = app.files.folder_states.remove(&folder) {
                let visible = std::mem::replace(&mut app.files, *hidden);
                let task = editor_ops::saved(app, &folder, &path, &sent, result);
                let completed = std::mem::replace(&mut app.files, visible);
                app.files.folder_states.insert(folder, Box::new(completed));
                return Some(task);
            }
            return Some(Task::none());
        }
        FilesMsg::DiskRead(folder, seen) => disk::apply(&mut app.files, &folder, seen),
        FilesMsg::DiskReview(path) => disk::review(&mut app.files, &path),
        FilesMsg::DiskChoice(choice) => return Some(disk::choose(app, choice)),
        FilesMsg::CloseChoice(choice) => return Some(editor_ops::close_choice(app, choice)),
        _ => return None,
    }
    Some(Task::none())
}

/// Scrolls the viewer to a one-based line once its editor tab is loaded.
pub(super) fn scroll_to_line(state: &crate::files_ui::FilesState, index: usize) -> Task<Msg> {
    let Some(tab) = state.tabs.get(index) else {
        return Task::none();
    };
    if !state.editors.contains_key(&tab.path) {
        return Task::none();
    }
    let Some(line) = tab.line else {
        return Task::none();
    };
    let y = line.saturating_sub(1) as f32 * crate::files_ui::LINE_HEIGHT;
    iced::widget::operation::scroll_to(
        crate::files_ui::viewer_id(),
        iced::widget::scrollable::AbsoluteOffset {
            x: Some(0.0),
            y: Some(y),
        },
    )
}
