//! The Recordings tab: recorded sessions, newest first, with named delete confirmations.

use crate::app::{App, Msg};
use crate::recordings::size_text;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Tone};
use dawsha_core::recording::RecordingEntry;
use iced::alignment::Alignment;
use iced::widget::{row, Column};
use iced::{Element, Length};

/// The body of the Recordings tab.
pub(super) fn recordings_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    body = body.push(
        row![
            iced::widget::Space::new().width(Length::Fill),
            ui::btn(&look, Kind::Ghost, "Refresh").on_press(Msg::ReadRecordings)
        ]
        .align_y(Alignment::Center),
    );
    match &app.panel.recordings.entries {
        None => body = body.push(ui::loading(&look, "Reading the recordings…")),
        Some(entries) if entries.is_empty() => {
            body = body.push(ui::empty_line(
                &look,
                "No recordings yet. Turn on Record sessions in Settings.",
            ))
        }
        Some(entries) => {
            for entry in entries {
                body = body.push(recording_row(entry, &look));
            }
        }
    }
    body.into()
}

fn recording_row(entry: &RecordingEntry, look: &Look) -> Element<'static, Msg> {
    let title = if entry.title.is_empty() {
        entry.id.clone()
    } else {
        entry.title.clone()
    };
    let details = format!(
        "{} · {} · {}",
        agent_name(&entry.agent),
        started_text(entry.started_at),
        size_text(entry.bytes)
    );
    let live = entry.live;
    let delete = ui::btn(look, Kind::DangerQuiet, "Delete").on_press_maybe((!live).then(|| {
        Msg::AskDeleteRecording {
            id: entry.id.clone(),
            title: title.clone(),
        }
    }));
    let mut row = ui::list_row(look, title.clone()).secondary(details);
    if live {
        row = row.trailing(ui::chip(look, Tone::Accent, "Recording now"));
    }
    row.trailing(delete).into()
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
