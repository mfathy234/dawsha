//! The Files screen: its activity rail, project explorer and open source files.

use super::{files_debug, files_explorer, files_scm, files_viewer};
use crate::app::files::editor::DiskNotice;
use crate::app::{App, Msg};
use crate::files_ui::{
    diagnostics_counts, CloseChoice, ConflictTarget, DiagnosticSeverity, Dialog, DiskChoice,
    DiskDialog, FilesMode, FilesMsg, FilesState,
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
    };
    let rail = column![
        rail_button(
            &look,
            ui::icons::FOLDER,
            "Explorer",
            app.files.mode == FilesMode::Explorer,
            FilesMode::Explorer
        ),
        rail_button(
            &look,
            ui::icons::SEARCH,
            "Search",
            app.files.mode == FilesMode::Search,
            FilesMode::Search
        ),
        rail_button(
            &look,
            ui::icons::BRANCH,
            "Source control",
            app.files.mode == FilesMode::SourceControl,
            FilesMode::SourceControl
        ),
        rail_button(
            &look,
            ui::icons::PLAY,
            "Run & Debug",
            app.files.mode == FilesMode::Debug,
            FilesMode::Debug
        ),
        rail_button(
            &look,
            ui::icons::CHECK,
            "Tests",
            app.files.mode == FilesMode::Tests,
            FilesMode::Tests
        ),
        rail_button(
            &look,
            ui::icons::CHART,
            "Profiler",
            app.files.mode == FilesMode::Profiler,
            FilesMode::Profiler
        ),
    ]
    .spacing(ui::tokens::SP1);
    let left = ui::card(&look, column![rail, explorer].spacing(ui::tokens::SP3))
        .width(Length::Fixed(330.0))
        .height(Length::Fill);
    let counts = diagnostics_counts(&app.files.diagnostics);
    let problems = problems(&app.files, &look, counts);
    let right_content: Element<'_, Msg> = if app.files.mode == FilesMode::Debug {
        let mut body = column![files_debug::panel(
            &app.files.debug,
            app.files.active_path(),
            p
        )];
        if !app.files.diagnostics.is_empty() {
            body = body.push(problems);
        }
        body.into()
    } else {
        let mut editor = column![files_viewer::tabs(&app.files, p)];
        if app.files.find_open {
            editor = editor.push(find_bar(&app.files, &look));
        }
        if let Some(notice) = disk_notice(&app.files, &look) {
            editor = editor.push(notice);
        }
        if let Some(status) = &app.files.workspace_typescript {
            let busy = app.files.workspace_typescript_action.is_some();
            let action = if busy {
                ui::btn(&look, Kind::Default, "Switching TypeScript server")
            } else if status.approved {
                if let Some(folder) = app.files.folder.clone() {
                    ui::btn(&look, Kind::Default, "Use the bundled TypeScript").on_press(
                        Msg::Files(FilesMsg::NavigationWorkspaceTypescriptChoose(folder, false)),
                    )
                } else {
                    ui::btn(&look, Kind::Default, "Use the bundled TypeScript")
                }
            } else {
                ui::btn(&look, Kind::Primary, "Run it").on_press(Msg::Files(
                    FilesMsg::NavigationWorkspaceTypescriptPrompt(true),
                ))
            };
            editor = editor.push(ui::callout(
                &look,
                ui::Severity::Info,
                format!(
                    "{} · {}",
                    if status.approved {
                        "Using workspace TypeScript"
                    } else {
                        "Workspace TypeScript available"
                    },
                    status.path
                ),
                Some(action.into()),
            ));
        }
        if let (Some(folder), Some(path), Some(status)) = (
            app.files.folder.as_ref(),
            app.files.active_path(),
            app.files.language_status.as_deref(),
        ) {
            let failed = status == "Stopped" || status == "No language server";
            if failed {
                let action = if app.files.language_can_install {
                    ui::btn(&look, Kind::Primary, "Install")
                        .on_press(Msg::Files(FilesMsg::NavigationInstall(folder.clone())))
                } else {
                    ui::btn(&look, Kind::Default, "Restart").on_press(Msg::Files(
                        FilesMsg::NavigationRestart(folder.clone(), path.to_string()),
                    ))
                };
                editor = editor.push(ui::callout(
                    &look,
                    ui::Severity::Warning,
                    format!("The language server needs attention: {status}"),
                    Some(action.into()),
                ));
            }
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
        editor = editor.push(viewer).push(problems);
        let editor =
            if app.files.stale_callers_request.is_some() || app.files.stale_callers.is_some() {
                ui::modal(
                    &look,
                    editor,
                    stale_callers_dialog(&app.files, &look),
                    Msg::Files(FilesMsg::StaleCallersCancel),
                )
            } else {
                editor.into()
            };
        if app.files.activity_open {
            row![
                iced::widget::container(editor).width(Length::Fill),
                iced::widget::container(file_activity_panel(&app.files, &look))
                    .width(Length::Fixed(300.0))
                    .height(Length::Fill)
            ]
            .spacing(ui::tokens::SP2)
            .height(Length::Fill)
            .into()
        } else {
            editor
        }
    };
    let right_content = if app.files.workspace_typescript_prompt.is_some() {
        if let (Some(folder), Some(status)) = (
            app.files.workspace_typescript_prompt.as_ref(),
            app.files.workspace_typescript.as_ref(),
        ) {
            let cancel = Msg::Files(FilesMsg::NavigationWorkspaceTypescriptPrompt(false));
            let body: Element<'static, Msg> = column![
                ui::t(&look, Role::Body, "The language server will run code from this project. Continue only if you trust it."),
                ui::t(&look, Role::MonoSm, status.path.clone()),
            ].spacing(ui::tokens::SP2).into();
            let confirm = ui::dialog_frame(
                &look,
                "Use this workspace's TypeScript?",
                body,
                vec![
                    ui::btn(&look, Kind::Default, "Cancel")
                        .on_press(cancel.clone())
                        .into(),
                    ui::btn(&look, Kind::Primary, "Run it")
                        .on_press(Msg::Files(FilesMsg::NavigationWorkspaceTypescriptChoose(
                            folder.clone(),
                            true,
                        )))
                        .into(),
                ],
            );
            ui::modal(&look, right_content, confirm, cancel)
        } else {
            right_content
        }
    } else {
        right_content
    };
    row![
        left,
        ui::card(&look, right_content)
            .width(Length::Fill)
            .height(Length::Fill)
    ]
    .spacing(ui::tokens::SP3)
    .padding(ui::tokens::SP3)
    .height(Length::Fill)
    .into()
}

fn file_activity_panel(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let Some(folder) = state.folder.as_deref() else {
        return ui::card(
            look,
            ui::empty_line(look, "Choose a project to see file activity."),
        )
        .into();
    };
    let Some(path) = state.active_path() else {
        return ui::card(
            look,
            ui::empty_line(look, "Open a file to see its activity."),
        )
        .into();
    };
    let content = match state
        .file_log
        .as_ref()
        .filter(|(loaded_folder, loaded_path, _)| loaded_folder == folder && loaded_path == path)
    {
        Some((_, _, Ok(commits))) if commits.is_empty() => {
            ui::empty_line(look, "No committed activity for this file yet.")
        }
        Some((_, _, Ok(commits))) => {
            let rows = commits.iter().map(|commit| {
                let date = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(commit.at)
                    .map_or_else(
                        || "Date unavailable".to_string(),
                        |at| at.format("%b %e, %Y").to_string(),
                    );
                ui::list_row(look, commit.subject.clone())
                    .secondary(format!("{} · {date}", commit.author))
                    .into()
            });
            ui::scroll(look, column(rows).spacing(ui::tokens::SP1))
        }
        Some((_, _, Err(error))) => ui::callout(
            look,
            ui::Severity::Error,
            error.clone(),
            Some(
                ui::btn(look, Kind::Default, "Retry")
                    .on_press(Msg::Files(FilesMsg::ActivityRetry))
                    .into(),
            ),
        ),
        None if state.file_log_request.as_ref()
            == Some(&(folder.to_string(), path.to_string())) =>
        {
            ui::loading(look, "Reading file activity...")
        }
        None => ui::empty_line(look, "File activity has not been read."),
    };
    ui::card_headed(look, "Activity", Vec::new(), content)
        .height(Length::Fill)
        .into()
}

fn stale_callers_dialog(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let search = ui::field(
        look,
        "Search stale callers",
        state.stale_callers_query.clone(),
    )
    .on_input(|query| Msg::Files(FilesMsg::StaleCallersSearch(query)));
    let mut body = column![search].spacing(ui::tokens::SP2);
    if state.stale_callers_request.is_some() {
        body = body.push(ui::loading(look, "Finding stale callers..."));
    } else if let Some(report) = &state.stale_callers {
        let query = state.stale_callers_query.to_lowercase();
        let mut count = 0;
        for symbol in &report.symbols {
            for hit in symbol
                .references
                .iter()
                .chain(symbol.implementations.iter())
            {
                if !query.is_empty()
                    && !symbol.symbol.preview.to_lowercase().contains(&query)
                    && !hit.path.to_lowercase().contains(&query)
                    && !hit.preview.to_lowercase().contains(&query)
                {
                    continue;
                }
                count += 1;
                body = body.push(
                    ui::list_row(look, format!("{} · {}", symbol.symbol.preview, hit.path))
                        .secondary(format!("Line {} · {}", hit.line, hit.preview))
                        .on_press(Msg::Files(FilesMsg::StaleCallersOpen(
                            hit.path.clone(),
                            hit.line,
                        ))),
                );
            }
        }
        if count == 0 {
            body = body.push(ui::empty_line(
                look,
                if query.is_empty() {
                    "No stale callers found."
                } else {
                    "No stale callers match this search."
                },
            ));
        }
    }
    let content: Element<'static, Msg> = ui::scroll(look, body);
    ui::dialog_frame(
        look,
        "Stale callers",
        content,
        vec![ui::btn(look, Kind::Default, "Close")
            .on_press(Msg::Files(FilesMsg::StaleCallersCancel))
            .into()],
    )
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

fn rail_button(
    look: &Look,
    icon: ui::icons::Icon,
    label: &'static str,
    selected: bool,
    mode: FilesMode,
) -> Element<'static, Msg> {
    ui::icon_btn(
        look,
        icon,
        label,
        IconSize::Lg,
        selected,
        Some(Msg::Files(FilesMsg::SetMode(mode))),
    )
}

fn problems(state: &FilesState, look: &Look, counts: (usize, usize)) -> Element<'static, Msg> {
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
