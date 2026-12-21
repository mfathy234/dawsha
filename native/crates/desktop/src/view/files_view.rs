//! The Files screen: explorer and search beside the open file tabs and read-only viewer.

use super::widgets::{control, danger, primary};
use super::{files_debug, files_explorer, files_scm, files_viewer};
use crate::app::{App, Msg};
use crate::files_ui::{
    diagnostics_counts, CloseChoice, DiagnosticSeverity, Dialog, FilesMode, FilesMsg, FilesState,
};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, text, Space, TextInput};
use iced::{Background, Border, Element, Length, Padding};

/// Draws the native Files layout using the active theme's palette.
pub(super) fn files_view(app: &App, p: Palette) -> Element<'_, Msg> {
    if app.files.mode == FilesMode::SourceControl {
        return files_scm::source_control(app, p);
    }
    let explorer = match app.files.mode {
        FilesMode::Explorer => files_explorer::explorer(&app.files, p),
        FilesMode::Search => files_explorer::search(&app.files, p),
        FilesMode::Tests => super::files_testing::testing_view(&app.files.testing, p),
        FilesMode::Profiler => super::files_profiler::profiler_view(&app.files.profiler, p),
        FilesMode::Debug => files_explorer::explorer(&app.files, p),
        FilesMode::SourceControl => files_explorer::explorer(&app.files, p),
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
    .spacing(6)
    .wrap();
    let mode_row_2 = row![
        mode_button(
            "Run & Debug",
            app.files.mode == FilesMode::Debug,
            FilesMode::Debug,
            p
        ),
        mode_button(
            "Tests",
            app.files.mode == FilesMode::Tests,
            FilesMode::Tests,
            p
        ),
        mode_button(
            "Profiler",
            app.files.mode == FilesMode::Profiler,
            FilesMode::Profiler,
            p
        ),
    ]
    .spacing(6)
    .wrap();
    let modes = column![mode_row, mode_row_2]
        .spacing(5)
        .padding(Padding::from([4.0, 4.0]));
    let left = container(column![modes, explorer].spacing(6))
        .width(Length::Fixed(330.0))
        .height(Length::Fill)
        .padding(8)
        .style(move |_| panel_style(p));
    let counts = diagnostics_counts(&app.files.diagnostics);
    let problems = problems(&app.files, p);
    let status = row![
        text(app.files.language_status.clone().unwrap_or_default())
            .size(11)
            .color(p.text2),
        iced::widget::Space::new().width(Length::Fill),
        text(format!("{} errors · {} warnings", counts.0, counts.1))
            .size(11)
            .color(p.text2),
    ]
    .padding(Padding::from([5.0, 10.0]));
    let right_content: Element<'_, Msg> = if app.files.mode == FilesMode::Debug {
        let mut debug_column = column![files_debug::panel(
            &app.files.debug,
            app.files.active_path(),
            p
        )];
        if !app.files.diagnostics.is_empty() {
            debug_column = debug_column.push(problems);
        }
        debug_column.into()
    } else {
        let mut editor_column = column![files_viewer::tabs(&app.files, p)];
        if app.files.find_open {
            editor_column = editor_column.push(find_bar(&app.files, p));
        }
        let viewer = files_viewer::viewer(
            &app.files,
            p,
            !app.settings.theme.is_light(),
            app.settings.font_size,
        );
        let viewer = if let Some(overlay) = super::files_nav::overlay(&app.files, p) {
            iced::widget::stack![viewer, overlay].into()
        } else {
            viewer
        };
        editor_column
            .push(viewer)
            .push(problems)
            .push(status)
            .into()
    };
    let right = container(right_content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| panel_style(p));
    container(row![left, right].spacing(8).padding(8))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn problems(state: &FilesState, p: Palette) -> Element<'static, Msg> {
    let mut entries = column![
        text("Problems").size(12).color(p.text),
        text(if state.diagnostics.is_empty() { "No problems. Errors and warnings from the language servers show here for the files you open.".to_string() } else { format!("{} problems", state.diagnostics.len()) }).size(11).color(p.text2)
    ]
    .spacing(3);
    let mut groups: std::collections::BTreeMap<&str, Vec<&crate::files_ui::Diagnostic>> =
        std::collections::BTreeMap::new();
    for diagnostic in &state.diagnostics {
        groups
            .entry(diagnostic.path.as_str())
            .or_default()
            .push(diagnostic);
    }
    for (path, diagnostics) in groups {
        entries = entries.push(
            text(format!("{}  ({})", path, diagnostics.len()))
                .size(11)
                .color(p.text2),
        );
        for diagnostic in diagnostics {
            let severity = match diagnostic.severity {
                DiagnosticSeverity::Error => "Error",
                DiagnosticSeverity::Warning => "Warning",
                DiagnosticSeverity::Information => "Info",
                DiagnosticSeverity::Hint => "Hint",
            };
            entries = entries.push(
                button(
                    text(format!(
                        "{severity}  Line {}  {}",
                        diagnostic.line, diagnostic.message
                    ))
                    .size(11)
                    .color(p.text),
                )
                .padding(Padding::from([3.0, 6.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::Files(FilesMsg::Open(
                    diagnostic.path.clone(),
                    Some(diagnostic.line),
                ))),
            );
        }
    }
    container(entries)
        .padding(Padding::from([7.0, 10.0]))
        .width(Length::Fill)
        .style(move |_| panel_style(p))
        .into()
}

fn find_bar(state: &FilesState, p: Palette) -> Element<'static, Msg> {
    row![
        TextInput::new("Find", &state.find_query)
            .on_input(|text| Msg::Files(FilesMsg::FindQuery(text)))
            .on_submit(Msg::Files(FilesMsg::FindNext))
            .padding(5)
            .width(Length::Fixed(180.0)),
        TextInput::new("Replace", &state.find_replacement)
            .on_input(|text| Msg::Files(FilesMsg::FindReplacement(text)))
            .padding(5)
            .width(Length::Fixed(180.0)),
        button(text("Next").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| crate::view::widgets::control(p, status, false))
            .on_press(Msg::Files(FilesMsg::FindNext)),
        button(text("Replace").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| crate::view::widgets::control(p, status, false))
            .on_press(Msg::Files(FilesMsg::FindReplace)),
        button(text("Replace all").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| crate::view::widgets::control(p, status, false))
            .on_press(Msg::Files(FilesMsg::FindReplaceAll)),
        button(text("×").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| crate::view::widgets::control(p, status, false))
            .on_press(Msg::Files(FilesMsg::FindClose)),
    ]
    .spacing(6)
    .padding(Padding::from([5.0, 8.0]))
    .wrap()
    .into()
}

fn mode_button(
    label: &'static str,
    selected: bool,
    mode: FilesMode,
    p: Palette,
) -> Element<'static, Msg> {
    super::widgets::segment(label, selected, Msg::Files(FilesMsg::SetMode(mode)), p)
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
                    text(format!("Current:\n{}", mine.join("\n")))
                        .size(11)
                        .color(p.text),
                );
                card = card.push(
                    text(format!("Incoming:\n{}", theirs.join("\n")))
                        .size(11)
                        .color(p.text),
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
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, status| control(
                            p,
                            status,
                            choice == Some(dawsha_files::Resolution::Mine)
                        ))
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
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, status| control(
                            p,
                            status,
                            choice == Some(dawsha_files::Resolution::Theirs)
                        ))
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
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, status| control(
                            p,
                            status,
                            choice == Some(dawsha_files::Resolution::Both)
                        ))
                        .on_press(Msg::Files(
                            FilesMsg::ScmResolveConflict(index, dawsha_files::Resolution::Both)
                        )),
                    ]
                    .spacing(6)
                    .wrap(),
                );
                index += 1;
            }
        }
        let ready = dawsha_files::all_resolved(&conflict.merge, &conflict.resolutions);
        let save = button(text("Save").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| primary(p, status));
        let save = if ready {
            save.on_press(Msg::Files(FilesMsg::ScmSaveConflict))
        } else {
            save
        };
        card = card.push(
            row![
                button(text("Cancel").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, status| control(p, status, false))
                    .on_press(Msg::Files(FilesMsg::ScmCancelConflict)),
                Space::new().width(Length::Fill),
                save,
            ]
            .spacing(6)
            .wrap(),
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
                button(text("Cancel").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::ScmDiscardConfirm(false))),
                button(text(format!("Discard {path}")).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| danger(p, s))
                    .on_press(Msg::Files(FilesMsg::ScmDiscardConfirm(true))),
            ]
            .spacing(6)
            .wrap(),
        ]
        .spacing(12)
        .width(Length::Fixed(420.0));
        return Some(super::dialogs::modal(card, p));
    }
    if let Some(index) = state.close_confirmation {
        let name = state
            .tabs
            .get(index)
            .map(|tab| tab.path.clone())
            .unwrap_or_default();
        let card = column![
            text(format!("Save changes to {name}?"))
                .size(16)
                .color(p.text),
            text("Your edits will be lost if you don't save them.")
                .size(13)
                .color(p.text2),
            row![
                button(text("Cancel").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Cancel))),
                button(text("Don't save").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| danger(p, s))
                    .on_press(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Discard))),
                button(text("Save").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| primary(p, s))
                    .on_press(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Save))),
            ]
            .spacing(6)
            .wrap(),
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
                button(text("Cancel").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::DialogCancel)),
                button(text(format!("Delete {name}")).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| danger(p, s))
                    .on_press(Msg::Files(FilesMsg::DialogConfirm)),
            ]
            .spacing(6)
            .wrap(),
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
            button(text("Cancel").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(FilesMsg::DialogCancel)),
            button(text(action).size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| primary(p, s))
                .on_press(Msg::Files(FilesMsg::DialogConfirm)),
        ]
        .spacing(6)
        .wrap(),
    );
    Some(super::dialogs::modal(card.width(Length::Fixed(420.0)), p))
}
