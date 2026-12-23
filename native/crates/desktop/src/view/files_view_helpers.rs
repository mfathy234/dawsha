//! Go to file, diagnostics, and find controls in the Files editor.

use crate::app::files::editor::DiskNotice;
use crate::app::Msg;
use crate::files_ui::{DiagnosticSeverity, FilesMsg, FilesState};
use crate::ui::{self, IconSize, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, row};
use iced::{Element, Length};

/// Draws the project file picker.
pub(super) fn go_to_picker(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let mut input = ui::field(look, "Search project files", &state.go_to_query)
        .id(crate::app::files::go_to_id())
        .search()
        .on_input(|query| Msg::Files(FilesMsg::GoToQuery(query)));
    if let Some(first) = state.go_to_results.first() {
        input = input.on_submit(Msg::Files(FilesMsg::GoToChoose(first.clone())));
    }
    let input = ui::on_escape(input, Msg::Files(FilesMsg::GoToClose));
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
        iced::widget::container(ui::scroll(look, rows.width(Length::Fill)))
            .height(Length::Fixed(320.0))
            .into()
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

/// Draws a changed or deleted file notice.
pub(super) fn disk_notice<'a>(state: &FilesState, look: &Look) -> Option<Element<'a, Msg>> {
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

/// Draws grouped language server diagnostics.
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
    ui::scroll(
        look,
        iced::widget::container(entries)
            .width(Length::Fill)
            .padding([ui::tokens::SP2, ui::tokens::SP3]),
    )
}

/// Draws find and replace controls for the active editor.
pub(super) fn find_bar(state: &FilesState, look: &Look) -> Element<'static, Msg> {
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
