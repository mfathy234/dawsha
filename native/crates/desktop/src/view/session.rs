//! The Session tab: how full the focused session's context is, and the files it wrote.

use super::panel::note;
use super::widgets::bold;
use crate::app::{App, Msg};
use crate::panel::SessionState;
use crate::session_outputs::SessionOutput;
use crate::theme::Palette;
use iced::widget::{column, row, text, Column};
use iced::{Element, Length};

/// The Context section's line when there is no context reading yet.
const NO_CONTEXT: &str = "Send a message to see context usage.";
/// The Outputs section's line when the session has written nothing (or has no log).
const EMPTY_OUTPUTS: &str = "Files this session writes show up here.";
/// The Outputs section's line while the first read runs.
const READING_OUTPUTS: &str = "Reading the session log.";

/// The body of the Session tab.
pub(super) fn session_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.panel.session;
    let mut body = Column::new().spacing(16);
    if let Some(error) = &state.error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    body = body.push(context_section(p));
    body.push(outputs_section(state, p)).into()
}

fn context_section(p: Palette) -> Column<'static, Msg> {
    column![heading("Context", p), note(NO_CONTEXT, p)].spacing(8)
}

fn outputs_section(state: &SessionState, p: Palette) -> Column<'static, Msg> {
    let mut section = column![heading("Outputs", p)].spacing(8);
    if state.outputs.is_empty() {
        let line = if state.loaded {
            EMPTY_OUTPUTS
        } else {
            READING_OUTPUTS
        };
        return section.push(note(line, p));
    }
    for output in &state.outputs {
        section = section.push(output_row(output, p));
    }
    section
}

fn output_row(output: &SessionOutput, p: Palette) -> Element<'static, Msg> {
    let mut names = column![text(output.name.clone()).size(12).color(p.text)].spacing(2);
    if !output.folder.is_empty() {
        names = names.push(text(output.folder.clone()).size(11).color(p.text3));
    }
    row![
        names.width(Length::Fill),
        text(output.kind.label()).size(11).color(p.text3),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn heading(title: &'static str, p: Palette) -> Element<'static, Msg> {
    text(title).size(13).color(p.text).font(bold()).into()
}
