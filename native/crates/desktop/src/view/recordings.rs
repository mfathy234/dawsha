//! The Recordings tab: recorded sessions, newest first, with named delete confirmations.

use crate::app::{App, Msg};
use crate::recordings::size_text;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Tone};
use dawsha_core::recording::RecordingEntry;
use iced::alignment::Alignment;
use iced::widget::{column, row, Column};
use iced::Element;

/// The body of the Recordings tab.
pub(super) fn recordings_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    if let Some(replay) = app.recording_replay.as_ref() {
        return replay_body(app, replay, &look);
    }
    let mut body = Column::new().spacing(ui::tokens::SP2);
    body = body.push(
        row![
            ui::t(&look, ui::Role::Secondary, recordings_summary(app)),
            ui::btn(&look, Kind::Ghost, "Open folder").on_press(Msg::OpenRecordingsFolder),
            ui::btn(&look, Kind::Ghost, "Refresh").on_press(Msg::ReadRecordings),
            ui::btn(&look, Kind::DangerQuiet, "Delete all…").on_press_maybe(
                app.panel
                    .recordings
                    .entries
                    .as_ref()
                    .map(|_| Msg::AskDeleteAllRecordings)
            )
        ]
        .align_y(Alignment::Center)
        .wrap(),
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

fn recordings_summary(app: &App) -> String {
    if app.panel.recordings.stats_loading {
        return "Recording statistics are loading".into();
    }
    app.panel.recordings.stats.map_or_else(
        || "Recordings".into(),
        |stats| format!("{} recordings · {}", stats.count, size_text(stats.bytes)),
    )
}

fn replay_body<'a>(
    app: &'a App,
    replay: &'a crate::recording_replay::Replay,
    look: &Look,
) -> Element<'a, Msg> {
    let playing = replay.playing;
    let live = app
        .panel
        .recordings
        .entries
        .as_ref()
        .is_some_and(|entries| {
            entries
                .iter()
                .any(|entry| entry.id == replay.id && entry.live)
        });
    let controls = row![
        ui::btn(look, Kind::Ghost, "Back to recordings").on_press(Msg::CloseRecordingReplay),
        ui::btn(look, Kind::Primary, if playing { "Pause" } else { "Play" })
            .on_press(Msg::SetReplayPlaying(!playing)),
        ui::field(look, "Recording title", app.recording_title_draft.clone())
            .on_input(Msg::RecordingTitleInput)
            .on_submit(Msg::SaveRecordingTitle)
            .label(if live {
                "Recording title (available when stopped)"
            } else {
                "Recording title"
            }),
        ui::btn(look, Kind::Ghost, "Save title")
            .on_press_maybe((!live).then_some(Msg::SaveRecordingTitle)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    let screen = replay.snapshot();
    let mut terminal = Column::new().spacing(0);
    for line in screen.lines {
        terminal = terminal.push(ui::t(look, ui::Role::Mono, line));
    }
    let position = format!(
        "{:.0} / {:.0} seconds · {} · {}",
        replay.position_ms / 1000.0,
        replay.total_ms / 1000.0,
        dawsha_system::agent_label(&replay.agent),
        replay.id,
    );
    column![
        controls,
        ui::tc(
            look,
            ui::Role::Secondary,
            ui::Ink::Text2,
            replay.title.clone()
        ),
        ui::tc(look, ui::Role::Secondary, ui::Ink::Text3, position),
        ui::card(look, terminal),
    ]
    .spacing(ui::tokens::SP3)
    .into()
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
    let actions = row![
        ui::btn(look, Kind::Ghost, "Replay").on_press(Msg::ReadRecording(entry.id.clone())),
        delete,
    ]
    .spacing(ui::tokens::SP1)
    .wrap();
    row.trailing(actions).into()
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
