//! The Files screen: explorer and search beside the open file tabs and read-only viewer.

use super::{files_explorer, files_scm, files_viewer};
use crate::app::{App, Msg};
use crate::files_ui::{Dialog, FilesMode, FilesMsg, FilesState};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, text, TextInput};
use iced::{Background, Border, Element, Length, Padding};

/// Draws the native Files layout using the active theme's palette.
pub(super) fn files_view(app: &App, p: Palette) -> Element<'_, Msg> {
    if app.files.mode == FilesMode::SourceControl {
        return files_scm::source_control(app, p);
    }
    let explorer = if app.files.mode == FilesMode::Explorer {
        files_explorer::explorer(&app.files, p)
    } else {
        files_explorer::search(&app.files, p)
    };
    let mode_row = row![
        mode_button(
            "Explorer",
            app.files.mode == FilesMode::Explorer,
            FilesMode::Explorer,
            p
        ),
        mode_button(
            "Search",
            app.files.mode == FilesMode::Search,
            FilesMode::Search,
            p
        ),
        mode_button(
            "Source control",
            app.files.mode == FilesMode::SourceControl,
            FilesMode::SourceControl,
            p
        ),
    ]
    .spacing(5)
    .padding(Padding::from([8.0, 8.0]));
    let left = container(column![mode_row, explorer].spacing(6))
        .width(Length::Fixed(330.0))
        .height(Length::Fill)
        .padding(8)
        .style(move |_| panel_style(p));
    let right = container(column![
        files_viewer::tabs(&app.files, p),
        files_viewer::viewer(&app.files, p)
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| panel_style(p));
    container(row![left, right].spacing(8).padding(8))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn mode_button(
    label: &'static str,
    selected: bool,
    mode: FilesMode,
    p: Palette,
) -> Element<'static, Msg> {
    button(
        text(label)
            .size(12)
            .color(if selected { p.text } else { p.text2 }),
    )
    .padding(Padding::from([4.0, 9.0]))
    .on_press(Msg::Files(FilesMsg::SetMode(mode)))
    .into()
}

fn panel_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.surface)),
        text_color: Some(p.text),
        border: Border {
            color: p.line,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..container::Style::default()
    }
}

/// Draws the active explorer dialog, including the shared confirmation modal for deletion.
pub(super) fn files_dialog(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    if let Some(conflict) = &state.scm.conflict {
        let mut card = column![
            text(format!("Resolve {}", conflict.path))
                .size(16)
                .color(p.text),
            text("Choose current, incoming, or both for each conflict.")
                .size(13)
                .color(p.text2),
        ]
        .spacing(10);
        let mut index = 0usize;
        for chunk in &conflict.merge.chunks {
            if let dawsha_files::MergeChunk::Conflict { mine, theirs, .. } = chunk {
                let choice = conflict.resolutions.get(index).copied().flatten();
                card = card.push(
                    text(format!(
                        "Conflict {}: current {} lines, incoming {} lines",
                        index + 1,
                        mine.len(),
                        theirs.len()
                    ))
                    .size(12)
                    .color(p.text2),
                );
                card = card.push(
                    row![
                        button(
                            text(if choice == Some(dawsha_files::Resolution::Mine) {
                                "Current ✓"
                            } else {
                                "Current"
                            })
                            .size(12)
                        )
                        .on_press(Msg::Files(
                            FilesMsg::ScmResolveConflict(index, dawsha_files::Resolution::Mine)
                        )),
                        button(
                            text(if choice == Some(dawsha_files::Resolution::Theirs) {
                                "Incoming ✓"
                            } else {
                                "Incoming"
                            })
                            .size(12)
                        )
                        .on_press(Msg::Files(
                            FilesMsg::ScmResolveConflict(index, dawsha_files::Resolution::Theirs)
                        )),
                        button(
                            text(if choice == Some(dawsha_files::Resolution::Both) {
                                "Both ✓"
                            } else {
                                "Both"
                            })
                            .size(12)
                        )
                        .on_press(Msg::Files(
                            FilesMsg::ScmResolveConflict(index, dawsha_files::Resolution::Both)
                        )),
                    ]
                    .spacing(6),
                );
                index += 1;
            }
        }
        let ready = dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions);
        let save = button(text("Save").size(13));
        let save = if ready {
            save.on_press(Msg::Files(FilesMsg::ScmSaveConflict))
        } else {
            save
        };
        card = card.push(
            row![
                button(text("Cancel").size(13)).on_press(Msg::Files(FilesMsg::ScmCancelConflict)),
                save,
            ]
            .spacing(8),
        );
        return Some(super::dialogs::modal(card.width(Length::Fixed(540.0)), p));
    }
    if let Some(path) = &state.scm.discard {
        let card = column![
            text(format!("Discard changes to {path}?"))
                .size(16)
                .color(p.text),
            text(format!(
                "This will discard changes to {path}. This cannot be undone."
            ))
            .size(13)
            .color(p.text2),
            row![
                button(text("Cancel").size(13))
                    .on_press(Msg::Files(FilesMsg::ScmDiscardConfirm(false))),
                button(text(format!("Discard {path}")).size(13))
                    .on_press(Msg::Files(FilesMsg::ScmDiscardConfirm(true))),
            ]
            .spacing(8),
        ]
        .spacing(12)
        .width(Length::Fixed(420.0));
        return Some(super::dialogs::modal(card, p));
    }
    let dialog = state.dialog.as_ref()?;
    if let Dialog::Delete { path, .. } = dialog {
        let name = dawsha_files::name_of(path).to_string();
        let card = column![
            text(format!("Delete {name}?")).size(16).color(p.text),
            text(format!("{name} will be moved to the Recycle Bin."))
                .size(13)
                .color(p.text2),
            row![
                button(text("Cancel").size(13)).on_press(Msg::Files(FilesMsg::DialogCancel)),
                button(text(format!("Delete {name}")).size(13))
                    .on_press(Msg::Files(FilesMsg::DialogConfirm)),
            ]
            .spacing(8),
        ]
        .spacing(12)
        .width(Length::Fixed(420.0));
        return Some(super::dialogs::modal(card, p));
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
    let input = TextInput::new("Name or folder", &value)
        .on_input(|value| Msg::Files(FilesMsg::DialogText(value)))
        .padding(7);
    let mut card = column![
        text(title).size(16).color(p.text),
        text(message).size(13).color(p.text2),
        input
    ]
    .spacing(10);
    if let Some(error) = error {
        card = card.push(text(error).size(12).color(p.err));
    }
    card = card.push(
        row![
            button(text("Cancel").size(13)).on_press(Msg::Files(FilesMsg::DialogCancel)),
            button(text(action).size(13)).on_press(Msg::Files(FilesMsg::DialogConfirm)),
        ]
        .spacing(8),
    );
    Some(super::dialogs::modal(card.width(Length::Fixed(420.0)), p))
}
