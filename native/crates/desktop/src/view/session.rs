//! The Session tab: how full the focused session's context is, and the files it wrote.

use crate::app::{App, Msg};
use crate::panel::SessionState;
use crate::session_outputs::SessionOutput;
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Lead, Look, Role, Tone};
use iced::widget::{column, Column};
use iced::Element;

/// The Context section's line when there is no context reading yet.
const NO_CONTEXT: &str = "Send a message to see context usage.";
/// The Outputs section's line when the session has written nothing (or has no log).
const EMPTY_OUTPUTS: &str = "Files this session writes show up here.";
/// The Outputs section's line while the first read runs.
const READING_OUTPUTS: &str = "Reading the session log.";

/// The body of the Session tab.
pub(super) fn session_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.session;
    let mut body = Column::new().spacing(ui::tokens::SP5);
    if let Some(error) = &state.error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    body = body.push(
        column![heading(&look, "Context"), ui::empty_line(&look, NO_CONTEXT)]
            .spacing(ui::tokens::SP2),
    );
    body.push(outputs_section(&look, state)).into()
}

/// The files the session wrote.
fn outputs_section(look: &Look, state: &SessionState) -> Column<'static, Msg> {
    let mut section = column![heading(look, "Outputs")].spacing(ui::tokens::SP_H);
    if state.outputs.is_empty() {
        let line = if state.loaded {
            EMPTY_OUTPUTS
        } else {
            READING_OUTPUTS
        };
        return section.push(ui::empty_line(look, line));
    }
    for output in &state.outputs {
        section = section.push(output_row(look, output));
    }
    section
}

fn output_row(look: &Look, output: &SessionOutput) -> Element<'static, Msg> {
    let mut item = ui::list_row(look, output.name.clone())
        .lead(Lead::Icon(icons::FILE))
        .trailing(ui::chip(look, Tone::Muted, output.kind.label()).size(ui::ChipSize::Sm));
    if !output.folder.is_empty() {
        item = item.secondary(output.folder.clone());
    }
    item.into()
}

fn heading(look: &Look, title: &'static str) -> Element<'static, Msg> {
    ui::t(look, Role::SectionTitle, title).into()
}
