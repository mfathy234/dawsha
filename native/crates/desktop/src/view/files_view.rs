//! The Files screen: its activity rail, project explorer and open source files.

use super::{files_explorer, files_scm, files_viewer};
use crate::app::files::editor::DiskNotice;
use crate::app::{App, Msg};
use crate::files_ui::{
    CloseChoice, ConflictTarget, DiagnosticSeverity, Dialog, DiskChoice, DiskDialog, FilesMode,
    FilesMsg, FilesSplitter, FilesState,
};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

/// Draws the Files layout using the shared design system.
pub(super) fn files_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let explorer = match app.files.mode {
        FilesMode::Explorer | FilesMode::Debug => files_explorer::explorer(&app.files, p),
        FilesMode::Search => files_explorer::search(&app.files, p),
        FilesMode::Tests => super::files_testing::testing_view(&app.files.testing, p),
        FilesMode::Profiler => super::files_profiler::profiler_view(&app.files.profiler, p),
        FilesMode::SourceControl => files_scm::source_control(app, p),
        FilesMode::History => files_explorer::history(&app.files, p),
        FilesMode::Config => files_explorer::config(&app.files, p),
        FilesMode::Workspaces => files_explorer::workspaces(&app.files, p),
        FilesMode::Timelines => super::files_timeline::view(&app.files, p),
    };
    let rail = super::files_rail::view(app, p);
    let left = ui::region(p.surface, explorer)
        .width(Length::Fixed(app.files.explorer_width.clamp(
            200.0,
            if app.window.width <= 1100.0 {
                226.0
            } else {
                560.0
            },
        )))
        .height(Length::Fill);
    let right_content: Element<'_, Msg> = {
        let mut editor = column![];
        if !app.files.tabs.is_empty() {
            editor = editor
                .push(files_viewer::tabs(&app.files, p))
                .push(files_path_bar(&app.files, &look));
        }
        if app
            .files
            .active_path()
            .and_then(|path| app.files.editors.get(path))
            .is_some_and(|document| document.truncated)
        {
            editor = editor.push(ui::callout(
                &look,
                ui::Severity::Info,
                "This file is larger than 5 MB. Only its first 2 MB are shown, and the file is read-only.",
                None,
            ));
        }
        if app.files.find_open {
            editor = editor.push(find_bar(&app.files, &look));
        }
        if let Some(notice) = disk_notice(&app.files, &look) {
            editor = editor.push(notice);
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
        editor
            .push(viewer)
            .push(super::files_bottom_panel::view(app, p))
            .push(super::files_status_bar::view(app, p))
            .into()
    };
    let inspector = super::files_side::view(app, p);
    let explorer_splitter = ui::splitter(
        &look,
        ui::SplitAxis::Vertical,
        "Resize explorer",
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
        Msg::Files(FilesMsg::ColumnResizeEnd),
    );
    let inspector_splitter: Option<Element<'_, Msg>> =
        (app.window.width >= 900.0 && !app.files.inspector_hidden).then(|| {
            ui::splitter(
                &look,
                ui::SplitAxis::Vertical,
                "Resize inspector",
                Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Inspector)),
                Msg::Files(FilesMsg::ColumnResizeEnd),
            )
        });
    let mut horizontal = row![rail, ui::seam_v(&look), left, explorer_splitter].push(
        ui::region(p.surface, right_content)
            .width(Length::Fill)
            .height(Length::Fill),
    );
    if let Some(splitter) = inspector_splitter {
        horizontal = horizontal.push(splitter);
    }
    horizontal = horizontal.push(inspector);
    let screen: Element<'_, Msg> = column![super::files_run_bar::view(app, p), horizontal]
        .height(Length::Fill)
        .into();
    let mut screen = if app.files.encoding_menu_open {
        match files_viewer::encoding_picker(&app.files, p) {
            Some(encoding) => iced::widget::stack![
                screen,
                ui::popup_layer(
                    encoding,
                    ui::Anchor::BottomEnd(220.0),
                    Msg::Files(FilesMsg::EncodingMenuToggle),
                )
            ]
            .into(),
            None => screen,
        }
    } else {
        screen
    };
    if app.files.go_to_open {
        screen = ui::modal(
            &look,
            screen,
            go_to_picker(&app.files, &look),
            Msg::Files(FilesMsg::GoToClose),
        );
    }
    if let Some(id) = &app.files.history.confirm_restore {
        let label = app
            .files
            .history
            .versions
            .iter()
            .find(|version| &version.id == id)
            .and_then(|version| version.label.as_deref())
            .unwrap_or("saved version");
        let item = format!("{} ({label})", app.files.active_path().unwrap_or("file"));
        ui::modal(
            &look,
            screen,
            ui::confirm(
                &look,
                ui::Verb::Restore,
                "version",
                &item,
                "will replace the active file. Its current buffer stays in History.",
                Msg::Files(FilesMsg::HistoryConfirmRestore(true)),
                Msg::Files(FilesMsg::HistoryConfirmRestore(false)),
            ),
            Msg::Files(FilesMsg::HistoryConfirmRestore(false)),
        )
    } else {
        screen
    }
}

fn go_to_picker(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let input = ui::field(look, "Search project files", &state.go_to_query)
        .search()
        .on_input(|query| Msg::Files(FilesMsg::GoToQuery(query)));
    let mut rows = column![].spacing(ui::tokens::SP1);
    for path in &state.go_to_results {
        rows = rows.push(
            ui::list_row(look, path.clone())
                .lead(ui::Lead::Icon(ui::icons::FILE))
                .compact()
                .on_press(Msg::Files(FilesMsg::GoToChoose(path.clone()))),
        );
    }
    let results: Element<'static, Msg> = if state.go_to_results.is_empty() {
        ui::empty_line(look, "No matching files.")
    } else {
        ui::scroll(look, rows.width(Length::Fill).height(Length::Fixed(320.0)))
    };
    ui::dialog_card(
        look,
        540.0,
        column![
            ui::t(look, Role::DialogTitle, "Go to file"),
            input,
            results,
            ui::btn(look, Kind::Ghost, "Close").on_press(Msg::Files(FilesMsg::GoToClose)),
        ]
        .spacing(ui::tokens::SP3),
    )
}

fn files_path_bar<'a>(state: &FilesState, look: &Look) -> Element<'a, Msg> {
    match state.active_path() {
        Some(path) => ui::group_header(look, path.replace('/', "  ›  "), Vec::new()),
        None => Space::new().height(Length::Shrink).into(),
    }
}

fn disk_notice<'a>(state: &FilesState, look: &Look) -> Option<Element<'a, Msg>> {
    let path = state.active_path()?;
    let document = state.editors.get(path)?;
    let text = match document.notice? {
        DiskNotice::Changed => "This file changed on disk.",
        DiskNotice::Deleted if document.is_dirty() => "This file was deleted on disk.",
        DiskNotice::Deleted => return None,
    };
    Some(
        row![
            ui::tc(look, Role::Secondary, Ink::Danger, text),
            ui::btn(look, Kind::Default, "Choose…")
                .on_press(Msg::Files(FilesMsg::DiskReview(path.to_string()))),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::alignment::Vertical::Center)
        .into(),
    )
}

pub(super) fn problems(
    state: &FilesState,
    look: &Look,
    counts: (usize, usize),
) -> Element<'static, Msg> {
    let summary = if state.diagnostics.is_empty() {
        "No problems. Errors and warnings from the language servers show here for the files you open.".to_string()
    } else {
        format!("{} problems", state.diagnostics.len())
    };
    let mut entries = column![
        ui::group_header(
            look,
            "Problems",
            vec![
                ui::chip(
                    look,
                    if counts.0 > 0 {
                        Tone::Error
                    } else {
                        Tone::Muted
                    },
                    format!("{} errors", counts.0)
                )
                .into(),
                ui::chip(
                    look,
                    if counts.1 > 0 {
                        Tone::Needs
                    } else {
                        Tone::Muted
                    },
                    format!("{} warnings", counts.1)
                )
                .into(),
            ],
        ),
        ui::t(look, Role::Secondary, summary),
    ]
    .spacing(ui::tokens::SP1);
    let mut groups: std::collections::BTreeMap<&str, Vec<&crate::files_ui::Diagnostic>> =
        std::collections::BTreeMap::new();
    for diagnostic in &state.diagnostics {
        groups
            .entry(diagnostic.path.as_str())
            .or_default()
            .push(diagnostic);
    }
    for (path, diagnostics) in groups {
        entries = entries.push(ui::group_header(
            look,
            format!("{} ({})", path, diagnostics.len()),
            Vec::new(),
        ));
        for diagnostic in diagnostics {
            let severity = match diagnostic.severity {
                DiagnosticSeverity::Error => ("Error", Tone::Error),
                DiagnosticSeverity::Warning => ("Warning", Tone::Needs),
                DiagnosticSeverity::Information => ("Info", Tone::Muted),
                DiagnosticSeverity::Hint => ("Hint", Tone::Muted),
            };
            entries = entries.push(
                ui::list_row(
                    look,
                    format!("Line {} · {}", diagnostic.line, diagnostic.message),
                )
                .lead(ui::Lead::Icon(ui::icons::CIRCLE_ALERT))
                .trailing(ui::chip(look, severity.1, severity.0))
                .on_press(Msg::Files(FilesMsg::Open(
                    diagnostic.path.clone(),
                    Some(diagnostic.line),
                ))),
            );
        }
    }
    ui::card(look, entries).width(Length::Fill).into()
}

fn find_bar(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    row![
        ui::field(look, "Find", &state.find_query)
            .compact()
            .on_input(|value| Msg::Files(FilesMsg::FindQuery(value)))
            .on_submit(Msg::Files(FilesMsg::FindNext)),
        ui::field(look, "Replace", &state.find_replacement)
            .compact()
            .on_input(|value| Msg::Files(FilesMsg::FindReplacement(value))),
        ui::btn(look, Kind::Default, "Next").on_press(Msg::Files(FilesMsg::FindNext)),
        ui::btn(look, Kind::Default, "Replace").on_press(Msg::Files(FilesMsg::FindReplace)),
        ui::btn(look, Kind::Default, "Replace all").on_press(Msg::Files(FilesMsg::FindReplaceAll)),
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Close find",
            IconSize::Sm,
            false,
            Some(Msg::Files(FilesMsg::FindClose))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

/// Draws the active Files modal while keeping the existing messages and consequences.
pub(super) fn files_dialog(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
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
