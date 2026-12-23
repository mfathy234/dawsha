//! Disk notices and diagnostics in the Files editor.

use crate::app::files::editor::DiskNotice;
use crate::app::Msg;
use crate::files_ui::{DiagnosticSeverity, FilesMsg, FilesState};
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use iced::widget::column;
use iced::{Element, Length};

/// Draws a changed or deleted file notice.
pub(super) fn disk_notice<'a>(state: &FilesState, look: &Look) -> Option<Element<'a, Msg>> {
    let path = state.active_path()?;
    let document = state.editors.get(path)?;
    let text = match document.notice? {
        DiskNotice::Changed => "This file changed on disk.",
        DiskNotice::Deleted if document.is_dirty() => "This file was deleted on disk.",
        DiskNotice::Deleted => return None,
    };
    Some(ui::callout(
        look,
        ui::Severity::Warning,
        text,
        Some(
            ui::btn(look, Kind::Default, "Choose…")
                .size(ui::Size::Sm)
                .on_press(Msg::Files(FilesMsg::DiskReview(path.to_string())))
                .into(),
        ),
    ))
}

fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// Draws grouped language server diagnostics.
pub(super) fn problems(
    state: &FilesState,
    look: &Look,
    counts: (usize, usize),
) -> Element<'static, Msg> {
    if state.diagnostics.is_empty() {
        return iced::widget::container(ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "No problems. Errors and warnings from the language servers show here for the files you open.",
        ))
        .width(Length::Fill)
        .padding([ui::tokens::SP3, ui::tokens::SP5])
        .into();
    }
    let chips = [
        (counts.0, Tone::Error, "error"),
        (counts.1, Tone::Needs, "warning"),
    ]
    .into_iter()
    .filter(|(count, _, _)| *count > 0)
    .map(|(count, tone, noun)| ui::chip(look, tone, counted(count, noun)).into())
    .collect();
    let total = counted(state.diagnostics.len(), "problem");
    let mut entries = column![ui::group_header(look, total, chips)].spacing(ui::tokens::SP1);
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
