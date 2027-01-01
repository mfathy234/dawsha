//! The explorer's menus: the row menu, the project and branch pickers, preview tabs and the tree's keys.

use super::{editor_ops, explorer, scm, App, Msg};
use crate::files_ui::{FilesMode, FilesMsg, FilesState, LocationMenu, RowMenu, ScmUi};
use dawsha_files::EntryKind;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::Task;

/// A second click on a preview tab's row within this time keeps the tab.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(500);

/// Handles the explorer's menu and picker messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::RowMenu(path, folder) => {
            app.files.select(&path);
            app.files.location_menu = None;
            app.files.row_menu = Some(RowMenu {
                path,
                folder,
                at: app.cursor_position,
            });
        }
        FilesMsg::MenusClose => close(&mut app.files),
        FilesMsg::MenuPick(picked) => {
            close(&mut app.files);
            return Some(super::files_update(app, *picked));
        }
        FilesMsg::CopyPath(path, relative) => return Some(copy_path(app, &path, relative)),
        FilesMsg::ShowChanges(path) => {
            return Some(Task::batch([
                super::files_update(app, FilesMsg::SetMode(FilesMode::SourceControl)),
                super::files_update(app, FilesMsg::Scm(ScmUi::Open(path))),
            ]));
        }
        FilesMsg::OpenPinned(path) => {
            if app.files.preview_tab.as_deref() == Some(path.as_str()) {
                app.files.preview_tab = None;
            }
            return Some(explorer::open(app, &path, None));
        }
        FilesMsg::OpenPreview(path) => return Some(open_preview(app, &path)),
        FilesMsg::LocationToggle(menu) => return Some(toggle_location(app, menu)),
        FilesMsg::ChooseFolder(folder) => {
            close(&mut app.files);
            let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
            app.files_choice = Some((session, folder));
        }
        _ => return None,
    }
    Some(Task::none())
}

fn close(state: &mut FilesState) {
    state.shell.tab_menu = None;
    state.shell.all_tabs = false;
    state.row_menu = None;
    state.location_menu = None;
}

fn toggle_location(app: &mut App, menu: LocationMenu) -> Task<Msg> {
    app.files.row_menu = None;
    if app.files.location_menu == Some(menu) {
        app.files.location_menu = None;
        return Task::none();
    }
    app.files.location_menu = Some(menu);
    match menu {
        LocationMenu::Project => Task::batch([
            super::files_update(app, FilesMsg::WorkspacesRefresh),
            super::shell::load_linked(app),
        ]),
        LocationMenu::Branch => {
            app.files.scm.branch_name.clear();
            Task::batch([
                super::files_update(app, FilesMsg::WorkspacesRefresh),
                scm::update(app, FilesMsg::ScmBranches),
                iced::widget::operation::focus(crate::files_ui::branch_field_id()),
            ])
        }
    }
}

/// Puts a path on the clipboard: the full one, or the one inside the project.
fn copy_path(app: &mut App, path: &str, relative: bool) -> Task<Msg> {
    let Some(folder) = app.files.folder.as_deref() else {
        return Task::none();
    };
    let text = if relative {
        path.to_string()
    } else {
        absolute(folder, path)
    };
    app.files.notice = Some("Path copied.".to_string());
    iced::clipboard::write(text)
}

/// The full path of a project path, joined with the separator the folder itself uses.
pub(crate) fn absolute(folder: &str, path: &str) -> String {
    let separator = if folder.contains('\\') && !folder.contains('/') {
        "\\"
    } else {
        "/"
    };
    let base = folder.trim_end_matches(['\\', '/']);
    if path.is_empty() {
        return base.to_string();
    }
    format!("{base}{separator}{}", path.replace('/', separator))
}

/// Opens a file in the preview tab, which the next file clicked takes over. A tab with edits, or one
/// being saved, is never taken over.
fn open_preview(app: &mut App, path: &str) -> Task<Msg> {
    let now = std::time::Instant::now();
    let again = app
        .files
        .preview_click
        .as_ref()
        .is_some_and(|(last, at)| last == path && now.duration_since(*at) <= DOUBLE_CLICK);
    app.files.preview_click = Some((path.to_string(), now));
    if app.files.tabs.iter().any(|tab| tab.path == path) {
        if again && app.files.preview_tab.as_deref() == Some(path) {
            app.files.preview_tab = None;
        }
        return explorer::open(app, path, None);
    }
    let place = app.files.preview_tab.take().and_then(|preview| {
        let kept = app
            .files
            .editors
            .get(&preview)
            .is_some_and(|document| document.is_dirty() || document.saving);
        let index = app.files.tabs.iter().position(|tab| tab.path == preview)?;
        (!kept).then(|| {
            editor_ops::close_tab(app, index);
            index
        })
    });
    let task = explorer::open(app, path, None);
    if let Some(index) = place {
        if let Some(from) = app.files.tabs.iter().position(|tab| tab.path == path) {
            let tab = app.files.tabs.remove(from);
            let to = index.min(app.files.tabs.len());
            app.files.tabs.insert(to, tab);
            app.files.active = Some(to);
        }
    }
    app.files.preview_tab = Some(path.to_string());
    task
}

/// The keys the tree answers while one of its rows is chosen and the editor does not have the cursor.
/// Keys typed into a text field never reach here.
pub(super) fn key(app: &mut App, pressed: &Key, modifiers: Modifiers) -> Option<Task<Msg>> {
    let state = &app.files;
    if matches!(pressed, Key::Named(Named::Escape))
        && (state.row_menu.is_some() || state.location_menu.is_some())
    {
        return Some(Task::done(Msg::Files(FilesMsg::MenusClose)));
    }
    if state.editor_focus
        || state.mode != FilesMode::Explorer
        || state.dialog.is_some()
        || state.go_to_open
    {
        return None;
    }
    let path = state.selected.clone()?;
    let listing = state.listing.as_ref()?;
    let folder = crate::files_tree::is_folder(&listing.files, &listing.ignored, &path);
    let control = modifiers.control();
    let shift = modifiers.shift();
    let alt = modifiers.alt();
    let delete = matches!(pressed, Key::Named(Named::Delete)) && !control && !alt;
    let message = match pressed {
        Key::Named(Named::ContextMenu) => FilesMsg::RowMenu(path, folder),
        Key::Named(Named::F10) if shift => FilesMsg::RowMenu(path, folder),
        Key::Named(Named::F2) => FilesMsg::AskRename(path),
        _ if delete || crate::input::command_delete(pressed, modifiers) => {
            let kind = if folder {
                EntryKind::Folder
            } else {
                EntryKind::File
            };
            FilesMsg::AskDelete(path, kind)
        }
        Key::Named(Named::Enter) if control && !alt && !shift && !folder => FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenVsCode {
                line: None,
                column: None,
            },
            Some(path),
        ),
        Key::Named(Named::Enter) if !control && !alt => {
            if folder {
                FilesMsg::ToggleFolder(path)
            } else {
                FilesMsg::OpenPinned(path)
            }
        }
        Key::Character(value) if alt && shift && value.eq_ignore_ascii_case("c") => {
            FilesMsg::CopyPath(path, control)
        }
        Key::Character(value) if alt && shift && value.eq_ignore_ascii_case("r") => {
            FilesMsg::FileAction(crate::file_actions::FileAction::Reveal, Some(path))
        }
        _ => return None,
    };
    Some(Task::done(Msg::Files(message)))
}

/// Keeps a preview tab for good once it has edits.
pub(super) fn settle_preview(state: &mut FilesState) {
    let edited = state.preview_tab.as_ref().is_some_and(|path| {
        state
            .editors
            .get(path)
            .is_some_and(crate::app::files::editor::EditorDocument::is_dirty)
    });
    if edited {
        state.preview_tab = None;
    }
}
