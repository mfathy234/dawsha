//! The replay page: the recorded terminal, what was true at this point, search and the playback bar.

use crate::app::{App, Msg};
use crate::recording_replay::Replay;
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, SegStyle, Size, Tone};
use dawsha_core::recording::RecordingEntry;
use iced::alignment::Alignment;
use iced::widget::{column, container, responsive, row, Column, Space};
use iced::{Element, Length};

const SIDE_WIDTH: f32 = 320.0;
const SIDE_NARROW: f32 = 280.0;
const FACT_LABEL: f32 = 88.0;
const NARROW: f32 = 900.0;

/// The page shown instead of the panes while a recording is open.
pub(super) fn replay_page(app: &App, p: Palette) -> Element<'_, Msg> {
    let Some(replay) = app.recording_replay.as_ref() else {
        return ui::empty_line(&Look::new(p), "Choose a recording to replay.");
    };
    responsive(move |size| page(app, replay, p, size.width < NARROW)).into()
}

fn page<'a>(app: &'a App, replay: &'a Replay, p: Palette, narrow: bool) -> Element<'a, Msg> {
    let look = Look::new(p);
    let entry = app
        .panel
        .recordings
        .entries
        .as_ref()
        .and_then(|entries| entries.iter().find(|entry| entry.id == replay.id));
    let side = column![
        facts(&look, replay, entry.map(|entry| entry.started_at), narrow),
        search(app, &look)
    ]
    .spacing(SP3)
    .width(Length::Fixed(if narrow { SIDE_NARROW } else { SIDE_WIDTH }));
    let middle = row![stage(app, replay, &look), side]
        .spacing(SP3)
        .height(Length::Fill);
    let mut body = column![header(&look, replay, entry, narrow)].spacing(SP3);
    if let Some(error) = &app.replay_seek_error {
        body = body.push(ui::callout(
            &look,
            ui::Severity::Error,
            error.clone(),
            Some(
                ui::btn(&look, Kind::Default, "Try again")
                    .size(Size::Sm)
                    .on_press(Msg::ReplaySeek(replay.position_ms))
                    .into(),
            ),
        ));
    }
    ui::page_fixed(body.push(middle).push(controls(&look, replay, narrow)))
}

fn header<'a>(
    look: &Look,
    replay: &'a Replay,
    entry: Option<&RecordingEntry>,
    narrow: bool,
) -> Element<'a, Msg> {
    let mut facts = Vec::new();
    if let Some(entry) = entry {
        if !entry.project_name.is_empty() {
            facts.push(entry.project_name.clone());
        }
    }
    facts.insert(0, dawsha_system::agent_label(&replay.agent).to_string());
    if let Some(entry) = entry {
        facts.push(when(entry.started_at, entry.ended_at));
    }
    let title = column![
        ui::line(look, Role::SectionTitle, Ink::Text, replay.title.clone()),
        ui::tc(look, Role::Secondary, Ink::Text2, facts.join(" · ")),
    ]
    .spacing(SP1)
    .width(Length::Fill);
    let mut bar = row![
        title,
        ui::btn(look, Kind::Ghost, "← Back").on_press(Msg::CloseRecordingReplay),
        ui::chip(look, Tone::Accent, "Replay"),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center);
    if entry.is_some_and(|entry| !entry.live) {
        bar = bar.push(ui::icon_btn(
            look,
            icons::ERASER,
            "Delete recording",
            IconSize::Md,
            false,
            Some(Msg::AskDeleteRecording {
                id: replay.id.clone(),
                title: replay.title.clone(),
            }),
        ));
    }
    if !narrow {
        bar = bar.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Read only. Nothing here changes your files.",
        ));
    }
    bar.into()
}

fn stage<'a>(app: &'a App, replay: &'a Replay, look: &Look) -> Element<'a, Msg> {
    let note = if app.recording_seek_target.is_some() {
        "Seeking…".to_string()
    } else {
        format!("of {} recorded", time(replay.recorded_total_ms()))
    };
    let head = row![
        ui::tc(
            look,
            Role::Mono,
            Ink::Text,
            time(replay.recorded_position_ms())
        ),
        ui::tc(look, Role::Secondary, Ink::Text3, note),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let terminal = super::terminal::terminal_snapshot(
        app,
        &replay.snapshot(),
        crate::pane::kind_of(&replay.agent),
        None,
        false,
        super::terminal::Links::default(),
        look.p,
    );
    ui::card(look, column![head, terminal].spacing(SP3))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn facts<'a>(
    look: &Look,
    replay: &Replay,
    started_at: Option<i64>,
    narrow: bool,
) -> Element<'a, Msg> {
    let fact = |label: &'static str, value: String| {
        row![
            container(ui::tc(look, Role::Secondary, Ink::Text3, label))
                .width(Length::Fixed(FACT_LABEL)),
            ui::t(look, Role::Mono, value),
        ]
        .spacing(SP2)
        .align_y(Alignment::Center)
    };
    let elapsed = time(replay.recorded_position_ms());
    let elapsed = if narrow {
        elapsed
    } else {
        format!("{elapsed} into the session")
    };
    let clock = started_at.map_or_else(
        || "—".to_string(),
        |start| clock_at(start, replay.recorded_position_ms()),
    );
    ui::card_headed(
        look,
        "At this point",
        Vec::new(),
        column![
            fact("Time elapsed", elapsed),
            fact("Clock time", clock),
            ui::btn(look, Kind::Default, "Copy screen text")
                .size(Size::Sm)
                .on_press(Msg::CopyReplayScreen),
        ]
        .spacing(SP2),
    )
    .width(Length::Fill)
    .into()
}

fn search<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let count = app.replay_search_hits.len();
    let status = if app.replay_search_query.trim().is_empty() {
        None
    } else if app.replay_searching {
        Some("Searching…".to_string())
    } else if count == 0 {
        Some("No matches in this recording.".to_string())
    } else {
        let noun = if count == 1 { "match" } else { "matches" };
        Some(format!("{count} {noun}. Enter jumps to the next."))
    };
    let mut body = column![ui::field(
        look,
        "Find text in this recording",
        app.replay_search_query.clone()
    )
    .on_input(Msg::ReplaySearch)
    .on_submit(Msg::ReplaySearchNext)]
    .spacing(SP2);
    if let Some(status) = status {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text3, status));
    }
    let hits = app
        .replay_search_hits
        .iter()
        .enumerate()
        .map(|(index, hit)| {
            ui::list_row(look, hit.line.trim().to_string())
                .lead(ui::Lead::Element(
                    ui::tc(look, Role::Mono, Ink::Text3, time(hit.at_ms)).into(),
                ))
                .selected(app.replay_search_current == Some(index))
                .on_press(Msg::ReplaySearchAt(hit.at_ms))
                .into()
        });
    body = body.push(ui::scroll(look, Column::with_children(hits)));
    ui::card_headed(look, "Search the recording", Vec::new(), body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn controls<'a>(look: &Look, replay: &'a Replay, narrow: bool) -> Element<'a, Msg> {
    let total = replay.total_ms.max(1.0);
    let marks = replay
        .markers
        .iter()
        .map(|marker| ui::SeekMarker {
            share: marker.at_ms / total,
            color: match marker.kind.as_str() {
                "prompt" => look.p.accent,
                "permission" => look.p.err,
                _ => look.p.text3,
            },
            tip: format!("{} at {}", marker_label(&marker.kind), time(marker.at_ms)),
            on_press: Msg::ReplaySeek(marker.at_ms),
        })
        .collect();
    let previous = replay
        .markers
        .iter()
        .rev()
        .find(|marker| marker.at_ms < replay.position_ms)
        .map_or(0.0, |marker| marker.at_ms);
    let next = replay
        .markers
        .iter()
        .find(|marker| marker.at_ms > replay.position_ms)
        .map_or(replay.total_ms, |marker| marker.at_ms);
    let (play_icon, play_tip) = if replay.playing {
        (icons::PAUSE, "Pause (Space)")
    } else {
        (icons::PLAY, "Play (Space)")
    };
    let tool =
        |icon, tip, message| ui::icon_btn(look, icon, tip, IconSize::Lg, false, Some(message));
    let mut buttons = row![
        tool(
            icons::SKIP_BACK,
            "Previous marker",
            Msg::ReplaySeek(previous)
        ),
        tool(play_icon, play_tip, Msg::SetReplayPlaying(!replay.playing)),
        tool(icons::SKIP_FORWARD, "Next marker", Msg::ReplaySeek(next)),
        ui::t(
            look,
            Role::Mono,
            format!("{} / {}", time(replay.position_ms), time(replay.total_ms))
        ),
        Space::new().width(Length::Fill),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    if !narrow {
        buttons = buttons
            .push(legend(look))
            .push(Space::new().width(Length::Fill));
    }
    let speed = ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        [1_u8, 4, 16]
            .into_iter()
            .map(|speed| {
                ui::segment(
                    format!("{speed}×"),
                    replay.speed == speed,
                    Msg::ReplaySpeed(speed),
                )
            })
            .collect(),
    );
    buttons = buttons.push(speed).push(ui::check(
        look,
        "Skip idle time",
        replay.skip_idle,
        Msg::ReplaySkipIdle,
    ));
    column![
        ui::seek_markers(look, marks),
        ui::seek_element(look, replay.position_ms, replay.total_ms, Msg::ReplaySeek),
        container(buttons).padding([SP1, 0.0]),
    ]
    .spacing(SP1)
    .into()
}

fn legend<'a>(look: &Look) -> Element<'a, Msg> {
    let item = |color, label: &'static str| {
        row![
            ui::swatch(color, SP2, SP2, SP1),
            ui::tc(look, Role::Secondary, Ink::Text3, label)
        ]
        .spacing(SP1)
        .align_y(Alignment::Center)
    };
    row![
        item(look.p.accent, "prompt"),
        item(look.p.err, "needs you"),
        item(look.p.text3, "ended"),
    ]
    .spacing(SP4)
    .into()
}

fn marker_label(kind: &str) -> &'static str {
    match kind {
        "prompt" => "Prompt sent",
        "permission" => "Needs you",
        "exit" => "Session ended",
        "paused" => "Recording paused",
        "resumed" => "Recording resumed",
        _ => "Recording stopped at size limit",
    }
}

fn when(started_at: i64, ended_at: Option<i64>) -> String {
    let local = |millis| {
        chrono::DateTime::from_timestamp_millis(millis).map(|at| at.with_timezone(&chrono::Local))
    };
    let Some(start) = local(started_at) else {
        return String::new();
    };
    let end = ended_at.and_then(local).map_or_else(
        || "running".to_string(),
        |end| end.format("%H:%M").to_string(),
    );
    format!("{} to {end}", start.format("%b %-d %H:%M"))
}

/// The wall clock, in local time, `position_ms` after the recording started.
fn clock_at(started_at: i64, position_ms: f64) -> String {
    let elapsed = std::time::Duration::try_from_secs_f64(position_ms / 1_000.0)
        .ok()
        .and_then(|duration| chrono::Duration::from_std(duration).ok());
    chrono::DateTime::from_timestamp_millis(started_at)
        .zip(elapsed)
        .map(|(start, elapsed)| {
            (start + elapsed)
                .with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}

fn time(milliseconds: f64) -> String {
    let seconds = std::time::Duration::try_from_secs_f64(milliseconds.max(0.0) / 1_000.0)
        .map_or(0, |duration| duration.as_secs());
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
