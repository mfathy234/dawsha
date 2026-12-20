//! The Recordings tab: the sessions the supervisor recorded, newest first. Delete asks first, naming the recording.

use super::panel::note;
use super::widgets::{bold, control};
use crate::app::{App, Msg};
use crate::recordings::size_text;
use crate::theme::Palette;
use dawsha_core::recording::RecordingEntry;
use iced::widget::{button, column, row, text, Column, Space};
use iced::{Alignment, Element, Length, Padding};

pub(super) fn recordings_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut body = Column::new().spacing(10);
    body = body.push(
        row![
            Space::new().width(Length::Fill),
            button(text("Refresh").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::ReadRecordings),
        ]
        .align_y(Alignment::Center),
    );
    match &app.panel.recordings.entries {
        None => body = body.push(note("Reading the recordings…", p)),
        Some(entries) if entries.is_empty() => {
            body = body.push(note(
                "No recordings yet. Turn on Record sessions in Settings.",
                p,
            ))
        }
        Some(entries) => {
            for entry in entries {
                body = body.push(recording_row(entry, p));
            }
        }
    }
    body.into()
}

fn recording_row(entry: &RecordingEntry, p: Palette) -> Element<'_, Msg> {
    let title = if entry.title.is_empty() {
        entry.id.clone()
    } else {
        entry.title.clone()
    };
    let state = if entry.live { " · Recording now" } else { "" };
    let details = format!(
        "{} · {} · {}{}",
        agent_name(&entry.agent),
        started_text(entry.started_at),
        size_text(entry.bytes),
        state
    );
    let delete = button(text("Delete").size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((!entry.live).then(|| Msg::AskDeleteRecording {
            id: entry.id.clone(),
            title: title.clone(),
        }));
    row![
        column![
            text(title.clone()).size(13).font(bold()).color(p.text),
            text(details).size(11).color(p.text3),
        ]
        .spacing(2)
        .width(Length::Fill),
        delete,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn agent_name(agent: &str) -> &str {
    dawsha_system::agent_label(agent)
}

fn started_text(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
