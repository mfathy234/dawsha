//! File dialogs for save conflicts, tab closing, restore, and project actions.

use crate::app::Msg;
use crate::files_ui::{
    CloseChoice, ConflictTarget, Dialog, DiskChoice, DiskDialog, FilesMsg, FilesState,
};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

/// Draws the active Files confirmation or editing dialog.
pub(super) fn files_dialog(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    if let Some(dialog) = super::super::files_scm::scm_dialog(&state.scm, &look) {
        return Some(dialog);
    }
    if let Some(conflict) = &state.scm.conflict {
        let mut body = column![
            ui::t(
                &look,
                Role::DialogTitle,
                format!("Resolve {}", conflict.path)
            ),
            ui::t(
                &look,
                Role::Body,
                "Choose current, incoming, or both for each conflict."
            ),
        ]
        .spacing(ui::tokens::SP3);
        let mut index = 0usize;
        for chunk in &conflict.merge.chunks {
            if let dawsha_files::MergeChunk::Conflict { mine, theirs, .. } = chunk {
                let choice = conflict.resolutions.get(index).copied().flatten();
                body = body
                    .push(ui::t(
                        &look,
                        Role::Secondary,
                        format!(
                            "Conflict {}: current {} lines, incoming {} lines",
                            index + 1,
                            mine.len(),
                            theirs.len()
                        ),
                    ))
                    .push(ui::t(
                        &look,
                        Role::MonoSm,
                        format!("Current:\n{}", mine.join("\n")),
                    ))
                    .push(ui::t(
                        &look,
                        Role::MonoSm,
                        format!("Incoming:\n{}", theirs.join("\n")),
                    ))
                    .push(
                        row![
                            ui::chip(
                                &look,
                                if choice == Some(dawsha_files::Resolution::Mine) {
                                    Tone::Accent
                                } else {
                                    Tone::Muted
                                },
                                "Current"
                            )
                            .on_press(Msg::Files(
                                FilesMsg::ScmResolveConflict(index, dawsha_files::Resolution::Mine)
                            )),
                            ui::chip(
                                &look,
                                if choice == Some(dawsha_files::Resolution::Theirs) {
                                    Tone::Accent
                                } else {
                                    Tone::Muted
                                },
                                "Incoming"
                            )
                            .on_press(Msg::Files(
                                FilesMsg::ScmResolveConflict(
                                    index,
                                    dawsha_files::Resolution::Theirs
                                )
                            )),
                            ui::chip(
                                &look,
                                if choice == Some(dawsha_files::Resolution::Both) {
                                    Tone::Accent
                                } else {
                                    Tone::Muted
                                },
                                "Both"
                            )
                            .on_press(Msg::Files(
                                FilesMsg::ScmResolveConflict(index, dawsha_files::Resolution::Both)
                            )),
                        ]
                        .spacing(ui::tokens::SP2)
                        .wrap(),
                    );
                index += 1;
            }
        }
        let ready = dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions);
        let label = match conflict.target {
            ConflictTarget::Working(_) => "Save",
            ConflictTarget::Editor(_) => "Use merged text",
        };
        let save = ui::btn(&look, Kind::Primary, label)
            .on_press_maybe(ready.then_some(Msg::Files(FilesMsg::ScmSaveConflict)));
        body = body.push(
            row![
                ui::btn(&look, Kind::Default, "Cancel")
                    .on_press(Msg::Files(FilesMsg::ScmCancelConflict)),
                Space::new().width(Length::Fill),
                save,
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
        return Some(ui::dialog_layer(&look, ui::dialog_card(&look, 540.0, body)));
    }
    if let Some(path) = &state.scm.discard {
        return Some(ui::dialog_layer(
            &look,
            ui::confirm(
                &look,
                ui::Verb::Discard,
                "file",
                path,
                "This cannot be undone.",
                Msg::Files(FilesMsg::ScmDiscardConfirm(true)),
                Msg::Files(FilesMsg::ScmDiscardConfirm(false)),
            ),
        ));
    }
    if let Some(dialog) = &state.disk_dialog {
        return Some(ui::dialog_layer(&look, disk_dialog(&look, dialog)));
    }
    if let Some(name) = &state.close_confirmation {
        let dialog = ui::dialog_frame(
            &look,
            format!("Save changes to {name}?"),
            ui::t(
                &look,
                Role::Body,
                "Your edits will be lost if you don't save them.",
            )
            .into(),
            vec![
                ui::btn(&look, Kind::Default, "Cancel")
                    .on_press(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Cancel)))
                    .into(),
                ui::btn(&look, Kind::DangerQuiet, "Don't save")
                    .on_press(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Discard)))
                    .into(),
                ui::btn(&look, Kind::Primary, "Save")
                    .on_press(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Save)))
                    .into(),
            ],
        );
        return Some(ui::dialog_layer(&look, dialog));
    }
    let dialog = state.dialog.as_ref()?;
    if let Dialog::Delete { path, .. } = dialog {
        let name = dawsha_files::name_of(path).to_string();
        return Some(ui::dialog_layer(
            &look,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "file",
                &name,
                "It will be moved to the Recycle Bin.",
                Msg::Files(FilesMsg::DialogConfirm),
                Msg::Files(FilesMsg::DialogCancel),
            ),
        ));
    }
    let (title, message, value, action, error) = match dialog {
        Dialog::New {
            kind,
            parent,
            name,
            error,
        } => (
            if *kind == dawsha_files::EntryKind::Folder {
                "New folder"
            } else {
                "New file"
            },
            if parent.is_empty() {
                "Create in the project folder.".to_string()
            } else {
                format!("Create in {parent}.")
            },
            name.clone(),
            "Create",
            error.clone(),
        ),
        Dialog::Rename { path, name, error } => (
            "Rename",
            format!("Rename {path}."),
            name.clone(),
            "Rename",
            error.clone(),
        ),
        Dialog::Move {
            path,
            destination,
            error,
        } => (
            "Move",
            format!("Move {path} to a project-relative folder."),
            destination.clone(),
            "Move",
            error.clone(),
        ),
        Dialog::Delete { .. } => return None,
    };
    let mut body = column![
        ui::t(&look, Role::DialogTitle, title),
        ui::t(&look, Role::Body, message),
        ui::field(&look, "Name or folder", value)
            .label("Name or folder")
            .on_input(|value| Msg::Files(FilesMsg::DialogText(value))),
    ]
    .spacing(ui::tokens::SP3);
    if let Some(error) = error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error));
    }
    body = body.push(
        row![
            ui::btn(&look, Kind::Default, "Cancel").on_press(Msg::Files(FilesMsg::DialogCancel)),
            ui::btn(&look, Kind::Primary, action).on_press(Msg::Files(FilesMsg::DialogConfirm)),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    );
    Some(ui::dialog_layer(&look, ui::dialog_card(&look, 420.0, body)))
}

fn disk_dialog<'a>(look: &Look, dialog: &DiskDialog) -> Element<'a, Msg> {
    let name = ui::dialog::shorten(dawsha_files::name_of(&dialog.path), 40);
    let choice = |choice| Msg::Files(FilesMsg::DiskChoice(choice));
    let mut actions =
        row![ui::btn(look, Kind::Default, "Cancel").on_press(choice(DiskChoice::Cancel))]
            .spacing(ui::tokens::SP2);
    let title = if dialog.seen.is_some() {
        actions = actions
            .push(ui::btn(look, Kind::Default, "Merge…").on_press(choice(DiskChoice::Merge)))
            .push(
                ui::btn(
                    look,
                    Kind::DangerQuiet,
                    format!("Reload {name} (discard my edits)"),
                )
                .on_press(choice(DiskChoice::Reload)),
            )
            .push(
                ui::btn(look, Kind::Danger, format!("Keep mine (overwrite {name})"))
                    .on_press(choice(DiskChoice::Overwrite)),
            );
        format!("{name} changed on disk.")
    } else {
        actions = actions.push(
            ui::btn(look, Kind::Primary, format!("Keep mine (recreate {name})"))
                .on_press(choice(DiskChoice::Overwrite)),
        );
        format!("{name} was deleted on disk.")
    };
    let body = column![
        ui::t(look, Role::DialogTitle, title),
        ui::t(look, Role::Body, "Nothing was saved."),
        actions.wrap(),
    ]
    .spacing(ui::tokens::SP3);
    ui::dialog_card(look, 540.0, body)
}
