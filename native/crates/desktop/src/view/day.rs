//! "The day in 30 seconds": the office as it was, the playhead, a lane per session and the totals.

use super::home_marks::agent_mark;
use crate::app::day::DayMsg;
use crate::app::{sidebar_data, App, Layout, Msg};
use crate::day_record::Stretch;
use crate::day_replay::{length, Day, Lane};
use crate::frame::model::{monogram, project_color, State};
use crate::pane::Kind as PaneKind;
use crate::theme::Palette;
use crate::ui::placed::{track, TrackSpot};
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP6};
use crate::ui::{self, dash, day_lane, icons, Choice, IconSize, Ink, Kind, Look, Role};
use crate::workshop::facts::rooms;
use crate::workshop::sign::Sign;
use crate::workshop::{stage, Room, View, Worker};
use chrono::{Local, NaiveDate, TimeZone, Timelike};
use iced::widget::{column, container, row, stack, Column, Row, Space};
use iced::{Alignment, Element, Length};
use std::sync::Arc;

const WIDEST: f32 = 1000.0;
/// The window is at least this high and wide for the office to be drawn.
const SCENE_FROM: (f32, f32) = (560.0, 560.0);
const PICKER: f32 = 200.0;
const LANE_HEIGHT: f32 = 40.0;
const GAP: f32 = SP3;
const DATE: &str = "%Y-%m-%d";

fn send(message: DayMsg) -> Msg {
    Msg::Day(message)
}

fn moment(ms: i64, format: &str) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map_or_else(String::new, |at| at.format(format).to_string())
}

fn day_name(date: NaiveDate) -> String {
    let today = Local::now().date_naive();
    if date == today {
        "Today".to_string()
    } else if Some(date) == today.pred_opt() {
        "Yesterday".to_string()
    } else {
        date.format("%a %-d %b").to_string()
    }
}

fn picker<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let state = &app.day_play;
    let mut days = state.days.clone();
    days.extend(state.shown);
    days.push(Local::now().date_naive());
    days.sort_unstable_by(|a, b| b.cmp(a));
    days.dedup();
    let choices = days
        .into_iter()
        .map(|date| Choice::new(date.format(DATE).to_string(), day_name(date)))
        .collect();
    let shown = state
        .shown
        .map_or_else(String::new, |date| date.format(DATE).to_string());
    ui::select_field(
        look,
        choices,
        &shown,
        PICKER,
        |id| match NaiveDate::parse_from_str(&id, DATE) {
            Ok(date) => send(DayMsg::Pick(date)),
            Err(_) => send(DayMsg::Scene),
        },
    )
}

fn kind_of(agent: &str) -> PaneKind {
    match agent {
        "codex" => PaneKind::Codex,
        "agy" => PaneKind::Antigravity,
        _ => PaneKind::Claude,
    }
}

/// The office at a moment: the sessions that were there, in their projects' rooms.
fn office(app: &App, day: &Day, at: i64) -> Vec<Room> {
    let projects = sidebar_data::projects(app);
    let mut held: Vec<Room> = Vec::new();
    for (index, lane) in (1..).zip(&day.lanes) {
        let Some(stretch) = lane.state_at(at) else {
            continue;
        };
        let worker = Worker {
            id: index,
            name: lane.name.clone(),
            model: None,
            kind: kind_of(&lane.agent),
            state: match stretch {
                Stretch::Working => State::Working,
                Stretch::Needs => State::Needs,
                Stretch::Finished => State::Done,
                Stretch::Resting => State::Idle,
            },
            limited: false,
            done: 0,
            total: 0,
            notes: 0,
            kept: false,
            helpers: Vec::new(),
        };
        if let Some(room) = held.iter_mut().find(|room| room.name == lane.project) {
            room.desks.push(worker);
            continue;
        }
        let project = projects.iter().find(|p| p.name == lane.project);
        let color = project_color(&lane.project, project.and_then(|p| p.color.as_deref()));
        let sign = project.map_or_else(
            || Arc::new(Sign::letters(&monogram(&lane.project), color)),
            |project| crate::app::workshop::sign_of(app, project),
        );
        held.push(Room {
            name: lane.project.clone(),
            color,
            sign,
            desks: vec![worker],
        });
    }
    rooms(held).0
}

fn scene<'a>(app: &App, look: &Look, day: &Day) -> Element<'a, Msg> {
    let at = app.day_play.at;
    let hour = Local
        .timestamp_millis_opt(at)
        .single()
        .map_or(12, |time| time.hour());
    let chosen = app.settings.workshop;
    let rooms = office(app, day, at);
    let view = View {
        slate: crate::app::workshop_slate::of_agents(&rooms),
        plans: Vec::new(),
        stand: None,
        rooms,
        day: (6..18).contains(&hour) && chosen.light.is_day(look.light),
        decor: chosen.decor,
        scenery: chosen.scenery,
        still: app.reduced_motion || !app.day_play.playing,
        picked: None,
        walking: false,
        card: 0.0,
        keys: false,
        review: None,
        resets: 0,
    };
    let height = (app.window.height * 0.38).clamp(200.0, 360.0);
    container(stage(view, |_| send(DayMsg::Scene)))
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

fn deck<'a>(app: &App, look: &Look, day: &Day) -> Element<'a, Msg> {
    let state = &app.day_play;
    let words = if state.playing {
        "Pause"
    } else if state.at >= day.to {
        "Play again"
    } else {
        "Play the day"
    };
    row![
        ui::btn(look, Kind::Primary, words).on_press(send(DayMsg::Toggle)),
        ui::line(look, Role::Display, Ink::Text, moment(state.at, "%H:%M")),
        ui::fill_line(look, Role::Body, Ink::Text2, day.said(state.at).to_string()),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center)
    .into()
}

/// Where a moment stands along the hours shown, from 0 to 1.
fn share(day: &Day, at: i64) -> f32 {
    ((at - day.from) as f64 / (day.to - day.from).max(1) as f64).clamp(0.0, 1.0) as f32
}

fn spot(day: &Day, from: i64, to: i64) -> TrackSpot {
    TrackSpot {
        at: share(day, from),
        width: Some(share(day, to) - share(day, from)),
        anchor: 0.0,
    }
}

fn lane_row<'a>(app: &App, look: &Look, day: &Day, lane: &Lane, names: f32) -> Element<'a, Msg> {
    let at = app.day_play.at;
    let word = lane.word_at(at, day);
    let ink = match lane.state_at(at) {
        Some(Stretch::Working) => Ink::Text2,
        Some(Stretch::Needs) => Ink::Needs,
        Some(Stretch::Finished) => Ink::Done,
        Some(Stretch::Resting) | None => Ink::Text3,
    };
    let name = row![
        agent_mark(look, kind_of(&lane.agent), app.settings.theme),
        column![
            ui::fill_line(look, Role::Label, Ink::Text, lane.name.clone()),
            ui::line(look, Role::Caption, ink, word),
        ]
        .width(Length::Fill),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let ground = day
        .recorded
        .iter()
        .map(|(from, to)| (spot(day, *from, *to), day_lane::ground(look)))
        .collect();
    let stretches = lane
        .spans
        .iter()
        .map(|span| {
            (
                spot(day, span.from, span.to),
                day_lane::stretch(look, span.state),
            )
        })
        .collect();
    row![
        container(name).width(Length::Fixed(names)).clip(true),
        stack![track(LANE_HEIGHT, ground), track(LANE_HEIGHT, stretches)].width(Length::Fill),
    ]
    .spacing(GAP)
    .align_y(Alignment::Center)
    .into()
}

fn lanes<'a>(app: &App, look: &Look, day: &Day, names: f32) -> Element<'a, Msg> {
    let rows = day
        .lanes
        .iter()
        .map(|lane| lane_row(app, look, day, lane, names));
    let rows = Column::with_children(rows).spacing(SP1);
    let head = dash::now_line(look, names + GAP, share(day, app.day_play.at));
    stack![rows, head].into()
}

fn legend<'a>(look: &Look, gaps: bool) -> Element<'a, Msg> {
    let words = [
        (Some(Stretch::Working), "Working"),
        (Some(Stretch::Needs), "Needs you"),
        (Some(Stretch::Finished), "Finished"),
        (Some(Stretch::Resting), "Resting"),
    ];
    let mut entries: Vec<Element<'a, Msg>> = words
        .into_iter()
        .map(|(state, word)| {
            row![
                day_lane::key(day_lane::color(look, state)),
                ui::line(look, Role::Secondary, Ink::Text2, word),
            ]
            .spacing(SP1)
            .align_y(Alignment::Center)
            .into()
        })
        .collect();
    if gaps {
        let words = "Empty: not recorded";
        entries.push(ui::line(look, Role::Secondary, Ink::Text2, words).into());
    }
    Row::with_children(entries).spacing(SP4).wrap().into()
}

fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The totals, once the playhead is at the end.
fn totals<'a>(look: &Look, day: &Day) -> Element<'a, Msg> {
    let all = day.totals();
    let line = [
        counted(all.sessions, "session", "sessions"),
        format!("{} working", length(all.working_ms)),
        format!("{} waiting for you", length(all.waiting_ms)),
        format!("{} finished", all.finished),
        counted(all.merged, "pull request merged", "pull requests merged"),
    ]
    .join(" · ");
    let mut list = column![ui::tc(look, Role::CardTitle, Ink::Text, line)].spacing(SP1);
    for merge in &day.merges {
        let words = format!("#{} {}", merge.number, merge.title);
        list = list.push(ui::tc(look, Role::Secondary, Ink::Text2, words));
    }
    list.into()
}

fn note<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let state = &app.day_play;
    let mut words = String::new();
    if let Some(first) = state.days.last() {
        words = format!("The record starts on {}", first.format("%a %-d %b"));
        let begins = state.day.as_ref().and_then(|day| day.recorded.first());
        if let Some((from, _)) = begins.filter(|_| state.shown == Some(*first)) {
            words.push_str(&format!(" at {}", moment(*from, "%H:%M")));
        }
        words.push_str(". ");
    }
    words.push_str(
        crate::system_words::on("Kept on this PC for 30 days. Only names, times, states and what was merged. No messages, no commands.", "Kept on this Mac for 30 days. Only names, times, states and what was merged. No messages, no commands."),
    );
    let mut list = column![ui::tc(look, Role::Secondary, Ink::Text3, words)].spacing(SP1);
    if !app.settings.record_day {
        let off = "Recording is off. You can turn it on in Settings, under Sessions.";
        list = list.push(ui::tc(look, Role::Secondary, Ink::Needs, off));
    }
    list.into()
}

fn content<'a>(app: &App, look: &Look, width: f32) -> Element<'a, Msg> {
    let lead =
        "Watch what your agents did, from the first one to sit down to the last one to finish.";
    let mut body = column![
        ui::tc(look, Role::Body, Ink::Text2, lead),
        picker(app, look)
    ]
    .spacing(SP3);
    if let Some(error) = &app.day_play.error {
        body = body.push(ui::tc(look, Role::Body, Ink::Danger, error.clone()));
    }
    match &app.day_play.day {
        None if app.day_play.error.is_none() => {
            body = body.push(ui::tc(look, Role::Body, Ink::Text3, "Reading the day…"));
        }
        None => {}
        Some(day) if day.lanes.is_empty() && day.merges.is_empty() => {
            let words = "Nothing is recorded for this day.";
            body = body.push(ui::tc(look, Role::Body, Ink::Text, words));
        }
        Some(day) => {
            let names = (width * 0.24).clamp(120.0, 210.0);
            let (wide, high) = SCENE_FROM;
            // The Workshop behind draws with the same picture buffers, so only one of them draws.
            let free = app.layout != Layout::Workshop;
            if free && app.window.width >= wide && app.window.height >= high {
                body = body.push(scene(app, look, day));
            }
            let seconds = |ms: i64| ms as f64 / 1000.0;
            let slider = ui::seek_element(
                look,
                seconds(app.day_play.at - day.from),
                seconds(day.to - day.from),
                |at| send(DayMsg::Seek(at)),
            );
            body = body
                .push(deck(app, look, day))
                .push(row![Space::new().width(Length::Fixed(names)), slider].spacing(GAP))
                .push(lanes(app, look, day, names))
                .push(legend(look, day.has_gaps()));
            if app.day_play.at >= day.to {
                body = body.push(totals(look, day));
            }
        }
    }
    container(body.push(note(app, look)))
        .padding(iced::Padding::ZERO.right(SP3))
        .width(Length::Fill)
        .into()
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if !app.day_play.open {
        return None;
    }
    let look = Look::new(p);
    let width = WIDEST.min(app.window.width - 2.0 * SP4);
    let height = (app.window.height - 140.0).max(240.0);
    let close = send(DayMsg::Close);
    let title = "The day in 30 seconds";
    let head = row![
        ui::fill_line(&look, Role::PageTitle, Ink::Text, title.to_string()),
        ui::icon_btn(
            &look,
            icons::CLOSE,
            "Close (Esc)",
            IconSize::Md,
            false,
            Some(close.clone())
        ),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let content = content(app, &look, width - 2.0 * SP6);
    let body = column![head, ui::scroll_fit(&look, content, height)].spacing(SP3);
    let card = ui::dialog_card(&look, width, body);
    Some(ui::dialog_layer_closing(&look, card, close))
}

/// The question before the record is deleted.
pub(super) fn delete_dialog<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    app.day_play.ask_delete.then(|| {
        let look = Look::new(p);
        let question = ui::confirm(
            &look,
            ui::Verb::Delete,
            "record",
            "Day record",
            crate::system_words::on(
                "holds every saved day on this PC. Deleting it cannot be undone.",
                "holds every saved day on this Mac. Deleting it cannot be undone.",
            ),
            send(DayMsg::Delete),
            send(DayMsg::Keep),
        );
        ui::dialog_layer(&look, question)
    })
}
