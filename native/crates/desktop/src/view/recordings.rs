//! The Recordings tab: recorded sessions, newest first, with named delete confirmations.

use crate::app::{App, Msg};
use crate::recordings::size_text;
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Kind, Look};
use dawsha_core::recording::RecordingEntry;
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// The body of the Recordings tab.
pub(super) fn recordings_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    let delete_count = app.panel.recordings.entries.as_ref().map_or(0, |entries| {
        entries.iter().filter(|entry| !entry.live).count()
    });
    let delete = (delete_count > 0).then_some(Msg::AskDeleteAllRecordings);
    body = body.push(
        row![
            container(ui::t(&look, ui::Role::Secondary, recordings_summary(app)))
                .width(Length::Fill),
            tool(
                &look,
                icons::FOLDER,
                "Open folder",
                Msg::OpenRecordingsFolder
            ),
            tool(&look, icons::REFRESH, "Refresh", Msg::ReadRecordings),
            ui::icon_btn(
                &look,
                icons::ERASER,
                "Delete all recordings",
                IconSize::Md,
                false,
                delete
            ),
        ]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center),
    );
    body = body.push(
        ui::field(
            &look,
            "Search recordings",
            app.panel.recordings.query.clone(),
        )
        .search()
        .on_input(Msg::RecordingSearch),
    );
    match &app.panel.recordings.entries {
        None => body = body.push(ui::loading(&look, "Reading the recordings…")),
        Some(entries) if app.panel.recordings.filtered_entries.is_empty() => {
            if !entries.is_empty() {
                body = body.push(ui::empty_line(&look, "No recordings match that."));
            } else if !app.settings.record_sessions {
                body = body.push(
                    column![
                        ui::empty_line(&look, "Recording is off, so there is nothing to replay."),
                        ui::t(
                            &look,
                            ui::Role::Secondary,
                            "When on, recordings stay on this PC and can be removed from Settings.",
                        ),
                        ui::btn(&look, Kind::Primary, "Turn on recording")
                            .on_press(Msg::SetRecordSessions(true)),
                    ]
                    .spacing(ui::tokens::SP2),
                );
            } else {
                body = body.push(ui::empty_line(
                    &look,
                    "No recordings yet. Sessions you start from now on are recorded.",
                ));
            }
        }
        Some(_) => {
            for entry in &app.panel.recordings.filtered_entries {
                body = body.push(recording_row(app, entry, &look));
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

fn tool<'a>(look: &Look, icon: icons::Icon, tip: &'a str, message: Msg) -> Element<'a, Msg> {
    ui::icon_btn(look, icon, tip, IconSize::Md, false, Some(message))
}

fn recording_row(app: &App, entry: &RecordingEntry, look: &Look) -> Element<'static, Msg> {
    let title = if entry.title.is_empty() && entry.project_name.is_empty() {
        "Untitled session".to_string()
    } else if entry.title.is_empty() {
        entry.project_name.clone()
    } else {
        entry.title.clone()
    };
    let details = [
        agent_name(&entry.agent).to_string(),
        started_text(entry.started_at),
        if entry.live {
            "recording now".into()
        } else {
            duration_text(entry)
        },
        size_text(entry.bytes),
        entry.project_name.clone(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let mut actions = row![tool(
        look,
        icons::REPLAY,
        "Replay",
        Msg::ReadRecording(entry.id.clone())
    )];
    let session = crate::recordings::session_id(&entry.id);
    if entry.live && crate::recordings::link_records(app.link.as_ref()) {
        if let Some(session) = session {
            let paused = app.recording_paused.get(&session).copied().unwrap_or(false);
            let (icon, tip) = if paused {
                (icons::PLAY, "Resume recording")
            } else {
                (icons::PAUSE, "Pause recording")
            };
            actions = actions.push(tool(
                look,
                icon,
                tip,
                Msg::SetRecordingPaused(session, !paused),
            ));
        }
    }
    let delete = (!entry.live).then(|| Msg::AskDeleteRecording {
        id: entry.id.clone(),
        title: title.clone(),
    });
    let actions = actions.push(ui::icon_btn(
        look,
        icons::CLOSE,
        "Delete recording",
        IconSize::Md,
        false,
        delete,
    ));
    ui::list_row(look, title)
        .secondary(details)
        .trailing(actions)
        .into()
}

fn agent_name(agent: &str) -> &str {
    dawsha_system::agent_label(agent)
}

fn started_text(millis: i64) -> String {
    chrono::DateTime::from_timestamp_millis(millis)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%b %-d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn duration_text(entry: &RecordingEntry) -> String {
    let ended = match entry.ended_at {
        Some(ended) => ended,
        None => entry.started_at,
    };
    let seconds =
        u64::try_from(ended.saturating_sub(entry.started_at).max(0) / 1_000).unwrap_or_default();
    if seconds >= 3_600 {
        format!("{}h {}m", seconds / 3_600, (seconds % 3_600) / 60)
    } else if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{}s", seconds)
    }
}
