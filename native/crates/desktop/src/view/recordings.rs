//! The Recordings tab: recorded sessions, newest first, with named delete confirmations.

use crate::app::{App, Msg};
use crate::recordings::size_text;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, SegStyle, Tone};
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
    let delete_count = app.panel.recordings.entries.as_ref().map_or(0, |entries| {
        entries.iter().filter(|entry| !entry.live).count()
    });
    let delete_noun = if delete_count == 1 {
        "recording"
    } else {
        "recordings"
    };
    let delete_label = format!("Delete all {delete_count} {delete_noun}");
    body = body.push(
        row![
            ui::t(&look, ui::Role::Secondary, recordings_summary(app)),
            ui::btn(&look, Kind::Ghost, "Open folder").on_press(Msg::OpenRecordingsFolder),
            ui::btn(&look, Kind::Ghost, "Refresh").on_press(Msg::ReadRecordings),
            ui::btn(&look, Kind::DangerQuiet, delete_label)
                .on_press_maybe((delete_count > 0).then_some(Msg::AskDeleteAllRecordings))
        ]
        .align_y(Alignment::Center)
        .wrap(),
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
    let live_controls = crate::recordings::link_records(app.link.as_ref());
    let speed = ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        [1_u8, 4, 16]
            .into_iter()
            .map(|speed| {
                ui::segment(
                    format!("{speed}x"),
                    replay.speed == speed,
                    Msg::ReplaySpeed(speed),
                )
            })
            .collect(),
    );
    let mut controls = row![
        ui::btn(look, Kind::Ghost, "Back to recordings").on_press(Msg::CloseRecordingReplay),
        ui::btn(look, Kind::Primary, if playing { "Pause" } else { "Play" })
            .on_press(Msg::SetReplayPlaying(!playing)),
        speed,
        ui::check(
            look,
            "Skip idle time",
            replay.skip_idle,
            Msg::ReplaySkipIdle
        ),
    ]
    .spacing(ui::tokens::SP2);
    if !live || live_controls {
        controls = controls
            .push(
                ui::field(look, "Recording title", app.recording_title_draft.clone())
                    .on_input(Msg::RecordingTitleInput)
                    .on_submit(Msg::SaveRecordingTitle)
                    .label(if live {
                        "Live recording title"
                    } else {
                        "Recording title"
                    }),
            )
            .push(ui::btn(look, Kind::Ghost, "Save title").on_press(Msg::SaveRecordingTitle));
    }
    let controls = controls.wrap();
    let screen = replay.snapshot();
    let terminal = super::terminal::terminal_snapshot(
        app,
        &screen,
        crate::pane::Kind::Shell,
        0,
        None,
        false,
        look.p,
    );
    let position = format!(
        "{} / {} · {} · {}",
        replay_time(replay.recorded_position_ms()),
        replay_time(replay.total_ms),
        dawsha_system::agent_label(&replay.agent),
        replay.id,
    );
    let markers = row(replay.markers.iter().map(|marker| {
        ui::chip(
            look,
            Tone::Muted,
            format!("{} · {}", marker.kind, replay_time(marker.at_ms)),
        )
        .on_press(Msg::ReplaySeek(marker.at_ms))
        .into()
    }))
    .spacing(ui::tokens::SP1)
    .wrap();
    column![
        controls,
        ui::tc(
            look,
            ui::Role::Secondary,
            ui::Ink::Text2,
            replay.title.clone()
        ),
        ui::tc(look, ui::Role::Secondary, ui::Ink::Text3, position),
        ui::seek_element(look, replay.position_ms, replay.total_ms, Msg::ReplaySeek),
        markers,
        ui::card(look, terminal),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

pub(super) fn replay_page<'a>(app: &'a App, palette: Palette) -> Element<'a, Msg> {
    let look = Look::new(palette);
    let Some(replay) = app.recording_replay.as_ref() else {
        return ui::empty_line(&look, "Choose a recording to replay.");
    };
    let header = ui::page_header(
        &look,
        replay.title.clone(),
        Some(format!(
            "{} · {} · {}",
            dawsha_system::agent_label(&replay.agent),
            replay.id,
            replay_time(replay.total_ms)
        )),
        vec![ui::btn(&look, Kind::Ghost, "Back to recordings")
            .on_press(Msg::CloseRecordingReplay)
            .into()],
    );
    let snapshot = replay.snapshot();
    let terminal = super::terminal::terminal_snapshot(
        app,
        &snapshot,
        crate::pane::Kind::Shell,
        0,
        None,
        false,
        palette,
    );
    let started_at = app
        .panel
        .recordings
        .entries
        .as_ref()
        .and_then(|entries| entries.iter().find(|entry| entry.id == replay.id))
        .map(|entry| entry.started_at);
    let elapsed = std::time::Duration::try_from_secs_f64(replay.recorded_position_ms() / 1_000.0)
        .ok()
        .and_then(|duration| chrono::Duration::from_std(duration).ok());
    let clock = started_at
        .and_then(chrono::DateTime::from_timestamp_millis)
        .zip(elapsed)
        .map(|(start, elapsed)| (start + elapsed).format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "—".into());
    let facts = ui::card_headed(
        &look,
        "At this point",
        Vec::new(),
        column![
            ui::setting_row(
                &look,
                "Time elapsed",
                None,
                ui::t(
                    &look,
                    ui::Role::Mono,
                    replay_time(replay.recorded_position_ms())
                )
            ),
            ui::setting_row(
                &look,
                "Clock time",
                None,
                ui::t(&look, ui::Role::Mono, clock)
            ),
            ui::btn(&look, Kind::Ghost, "Copy screen text").on_press(Msg::CopyReplayScreen),
        ]
        .spacing(ui::tokens::SP2),
    );
    let hits = app
        .replay_search_hits
        .iter()
        .map(|hit| {
            ui::btn(
                &look,
                Kind::Ghost,
                format!("{}  {}", replay_time(hit.at_ms), hit.line),
            )
            .fill()
            .on_press(Msg::ReplaySearchAt(hit.at_ms))
            .into()
        })
        .collect::<Vec<_>>();
    let search = ui::card_headed(
        &look,
        "Search the recording",
        Vec::new(),
        column![
            ui::field(
                &look,
                "Find text in this recording",
                app.replay_search_query.clone()
            )
            .on_input(Msg::ReplaySearch),
            ui::panel(&look, hits),
        ]
        .spacing(ui::tokens::SP2),
    );
    let side = column![facts, search]
        .spacing(ui::tokens::SP3)
        .width(iced::Length::Fixed(340.0));
    let stage = ui::card_headed(&look, "Recorded terminal", Vec::new(), terminal);
    let middle = row![
        stage.width(iced::Length::Fill).height(iced::Length::Fill),
        side
    ]
    .spacing(ui::tokens::SP3)
    .height(iced::Length::Fill);
    let markers = row(replay.markers.iter().map(|marker| {
        ui::chip(
            &look,
            Tone::Muted,
            format!("{} · {}", marker.kind, replay_time(marker.at_ms)),
        )
        .on_press(Msg::ReplaySeek(marker.at_ms))
        .into()
    }))
    .spacing(ui::tokens::SP1)
    .wrap();
    let speed = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        [1_u8, 4, 16]
            .into_iter()
            .map(|speed| {
                ui::segment(
                    format!("{speed}x"),
                    replay.speed == speed,
                    Msg::ReplaySpeed(speed),
                )
            })
            .collect(),
    );
    let controls = column![
        ui::seek_element(&look, replay.position_ms, replay.total_ms, Msg::ReplaySeek),
        markers,
        row![
            ui::btn(&look, Kind::Ghost, "Previous marker").on_press(Msg::ReplaySeek(
                replay
                    .markers
                    .iter()
                    .rev()
                    .find(|marker| marker.at_ms < replay.position_ms)
                    .map_or(0.0, |marker| marker.at_ms)
            )),
            ui::btn(
                &look,
                Kind::Primary,
                if replay.playing { "Pause" } else { "Play" }
            )
            .on_press(Msg::SetReplayPlaying(!replay.playing)),
            ui::btn(&look, Kind::Ghost, "Next marker").on_press(Msg::ReplaySeek(
                replay
                    .markers
                    .iter()
                    .find(|marker| marker.at_ms > replay.position_ms)
                    .map_or(replay.total_ms, |marker| marker.at_ms)
            )),
            ui::tc(
                &look,
                ui::Role::Mono,
                ui::Ink::Text,
                format!(
                    "{} / {}",
                    replay_time(replay.position_ms),
                    replay_time(replay.total_ms)
                )
            ),
            speed,
            ui::check(
                &look,
                "Skip idle time",
                replay.skip_idle,
                Msg::ReplaySkipIdle
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .wrap(),
    ]
    .spacing(ui::tokens::SP2);
    ui::page_fixed(column![header, middle, controls].spacing(ui::tokens::SP3))
}

fn replay_time(milliseconds: f64) -> String {
    let seconds = (milliseconds.max(0.0) / 1_000.0).floor() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn recording_row(app: &App, entry: &RecordingEntry, look: &Look) -> Element<'static, Msg> {
    let title = if entry.title.is_empty() && entry.project_name.is_empty() {
        "Untitled session".to_string()
    } else if entry.title.is_empty() {
        entry.project_name.clone()
    } else {
        entry.title.clone()
    };
    let details = format!(
        "{} · {} · {} · {} · {}",
        entry.project_name,
        agent_name(&entry.agent),
        started_text(entry.started_at),
        if entry.live {
            "recording now".into()
        } else {
            duration_text(entry)
        },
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
    let session = crate::recordings::session_id(&entry.id);
    let paused =
        session.is_some_and(|session| app.recording_paused.get(&session).copied().unwrap_or(false));
    let mut actions =
        row![ui::btn(look, Kind::Ghost, "Replay").on_press(Msg::ReadRecording(entry.id.clone()))];
    if live && crate::recordings::link_records(app.link.as_ref()) {
        if let Some(session) = session {
            actions = actions.push(
                ui::btn(
                    look,
                    Kind::Default,
                    if paused {
                        "Resume recording"
                    } else {
                        "Pause recording"
                    },
                )
                .on_press(Msg::SetRecordingPaused(session, !paused)),
            );
        }
    }
    let actions = actions.push(delete).spacing(ui::tokens::SP1).wrap();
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
