//! Explorer dialogs and filesystem writes for the Files screen.

use dawsha_files::{entry_name_error, name_of, parent_of, EntryKind};
use iced::Task;

use crate::app::{App, Msg};
use crate::files_load::{create, rename};
use crate::files_tree::{child_names, child_path, is_folder};
use crate::files_ui::{Dialog, FilesMsg, FilesState, Written};

fn wrap(message: FilesMsg) -> Msg {
    Msg::Files(message)
}
/// The folder a new entry goes into: the selected folder, or the folder the selected file sits in.
fn parent_for_new(state: &FilesState) -> String {
    let Some(selected) = state.selected.as_deref() else {
        return String::new();
    };
    match &state.listing {
        Some(listing) if is_folder(&listing.files, &listing.ignored, selected) => {
            selected.to_string()
        }
        _ => parent_of(selected).to_string(),
    }
}

pub(super) fn ask_new(state: &mut FilesState, kind: EntryKind) {
    let parent = parent_for_new(state);
    if !parent.is_empty() {
        state.open_folders.insert(parent.clone());
    }
    state.dialog = Some(Dialog::New {
        kind,
        parent,
        name: String::new(),
        error: None,
    });
}

pub(super) fn set_dialog_text(state: &mut FilesState, text: String) {
    state.dialog = match state.dialog.take() {
        Some(Dialog::New { kind, parent, .. }) => Some(Dialog::New {
            kind,
            parent,
            name: text,
            error: None,
        }),
        Some(Dialog::Rename { path, .. }) => Some(Dialog::Rename {
            path,
            name: text,
            error: None,
        }),
        Some(Dialog::Move { path, .. }) => Some(Dialog::Move {
            path,
            destination: text,
            error: None,
        }),
        other => other,
    };
}

/// The names already in a folder, which a new or moved name must not repeat.
fn siblings(state: &FilesState, parent: &str) -> Vec<String> {
    state
        .listing
        .as_ref()
        .map(|listing| child_names(&listing.files, &listing.ignored, parent))
        .unwrap_or_default()
}

/// Puts the refusal in the open dialog's box. A delete has no box, so its refusal goes to the notice.
fn set_dialog_error(state: &mut FilesState, error: String) {
    state.dialog = match state.dialog.take() {
        Some(Dialog::New {
            kind, parent, name, ..
        }) => Some(Dialog::New {
            kind,
            parent,
            name,
            error: Some(error),
        }),
        Some(Dialog::Rename { path, name, .. }) => Some(Dialog::Rename {
            path,
            name,
            error: Some(error),
        }),
        Some(Dialog::Move {
            path, destination, ..
        }) => Some(Dialog::Move {
            path,
            destination,
            error: Some(error),
        }),
        Some(Dialog::Delete { path, kind }) => {
            state.notice = Some(error);
            Some(Dialog::Delete { path, kind })
        }
        None => {
            state.notice = Some(error);
            None
        }
    };
}

/// Whether a new or moved name may be used; a refused one is shown in the open dialog.
fn name_ok(state: &mut FilesState, name: &str, siblings: &[String], current: Option<&str>) -> bool {
    match entry_name_error(name.trim(), siblings, current) {
        None => true,
        Some(error) => {
            set_dialog_error(state, error);
            false
        }
    }
}

/// One explorer write, as the dialog asked for it.
enum Write {
    Create(EntryKind, String),
    Move(String, String),
    Delete(String),
}

/// Checks the dialog's name (or destination) and starts the write it asks for. A refused name stays in the dialog.
pub(super) fn confirm(app: &mut App) -> Task<Msg> {
    if app.files.writing {
        return Task::none();
    }
    let (Some(folder), Some(dialog)) = (app.files.folder.clone(), app.files.dialog.clone()) else {
        return Task::none();
    };
    let mut projects = app.settings.project_folders();
    if let Some(default) = &app.settings.folder {
        if !projects.iter().any(|known| known == default) {
            projects.push(default.clone());
        }
    }
    let Some(write) = plan_write(&mut app.files, dialog) else {
        return Task::none();
    };
    app.files.writing = true;
    crate::work::perform(
        async move { run_write(&folder, &projects, write) },
        |result| wrap(FilesMsg::Written(result)),
    )
}

fn plan_write(state: &mut FilesState, dialog: Dialog) -> Option<Write> {
    match dialog {
        Dialog::New {
            kind, parent, name, ..
        } => {
            let siblings = siblings(state, &parent);
            name_ok(state, &name, &siblings, None)
                .then(|| Write::Create(kind, child_path(&parent, name.trim())))
        }
        Dialog::Rename { path, name, .. } => {
            let parent = parent_of(&path).to_string();
            let siblings = siblings(state, &parent);
            name_ok(state, &name, &siblings, Some(name_of(&path)))
                .then(|| Write::Move(path.clone(), child_path(&parent, name.trim())))
        }
        Dialog::Move {
            path, destination, ..
        } => {
            let destination = destination.trim().trim_matches('/').to_string();
            let name = name_of(&path).to_string();
            let siblings = siblings(state, &destination);
            name_ok(state, &name, &siblings, None)
                .then(|| Write::Move(path.clone(), child_path(&destination, &name)))
        }
        Dialog::Delete { path, .. } => Some(Write::Delete(path)),
    }
}

fn run_write(folder: &str, projects: &[String], write: Write) -> Result<Written, String> {
    match write {
        Write::Create(kind, path) => create(folder, &path, kind).map(|()| Written::Created(path)),
        Write::Move(from, to) => rename(folder, &from, &to).map(|()| Written::Moved { from, to }),
        Write::Delete(path) => crate::app::files::trash_project::trash_project_path(
            projects,
            folder,
            &path,
            |target| trash::delete(target).map_err(|error| error.to_string()),
        )
        .map(|()| Written::Deleted(path)),
    }
}

pub(super) fn written(app: &mut App, result: Result<Written, String>) -> Task<Msg> {
    app.files.writing = false;
    match result {
        Ok(done) => {
            app.files.dialog = None;
            app.files.notice = Some(finished_text(&done));
            follow(&mut app.files, &done);
            super::refresh(app)
        }
        Err(error) => {
            if app.files.dialog.is_some() {
                set_dialog_error(&mut app.files, error);
            } else {
                app.files.notice = Some(error);
            }
            Task::none()
        }
    }
}

fn finished_text(done: &Written) -> String {
    match done {
        Written::Created(path) => format!("Created {}.", name_of(path)),
        Written::Moved { to, .. } => format!("Moved to {to}."),
        Written::Deleted(path) => format!(
            "Moved {} to the {}.",
            name_of(path),
            crate::system_words::on("Recycle Bin", "Trash")
        ),
    }
}

/// Tabs and the selection follow an explorer write: moved files keep their tabs, deleted ones lose them.
fn follow(state: &mut FilesState, done: &Written) {
    match done {
        Written::Created(path) => state.select(path),
        Written::Moved { from, to } => {
            state.follow_move(from, to);
            state.select(to);
        }
        Written::Deleted(path) => {
            state.forget_path(path);
            state.selected = None;
        }
    }
}
