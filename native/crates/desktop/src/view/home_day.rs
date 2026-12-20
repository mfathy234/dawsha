//! The day timeline on Home: today's sessions as bars across the hours of the day, one lane per run of sessions that do
//! not overlap, with the footer's counts and the legend.

use crate::app::{App, Msg};
use crate::home::card_state;
use crate::home::CardState;
use crate::home_day::{
    axis_labels, bar_fact, day_axis, day_footer, day_sessions, day_start, footer_words,
    layout_lanes, DayAxis, DayLane, DaySession, PaneDay,
};
use crate::services::now_millis;
use crate::settings::Theme;
use crate::theme::Palette;
use crate::view::home::{card, tone_of};
use crate::view::panel::note;
use crate::view::widgets::{mark_view, row_style, surface};
use iced::widget::{button, container, row, text, Column, Container, Row, Space};
use iced::{Color, Element, Length};

use super::home::rounded;

const NAME_WIDTH: f32 = 150.0;
const LABEL_WIDTH: f32 = 40.0;
const TRACK_UNITS: f64 = 1000.0;
const BAR_HEIGHT: f32 = 20.0;
const TINT: f32 = 0.18;
const LEGEND: [(CardState, &str); 4] = [
    (CardState::Done, "Done"),
    (CardState::Working, "Working"),
    (CardState::Needs, "Needs you"),
    (CardState::Idle, "Idle"),
];

pub(super) fn day_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let now = now_millis();
    let start = day_start(now);
    let panes = pane_days(app);
    let sessions = day_sessions(&panes, &app.home.day, now, start);
    let mut body = Column::new().spacing(10);
    if let Some(error) = &app.home.day_error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    if sessions.is_empty() {
        let message = if app.home.recap.is_none() && app.home.day_error.is_none() {
            "Reading today’s sessions…"
        } else {
            "No sessions yet today."
        };
        body = body.push(note(message, p));
    } else {
        body = body.push(timeline(&sessions, now, start, app.settings.theme, p));
    }
    card("Day", body, p)
}

fn pane_days(app: &App) -> Vec<PaneDay> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some())
        .map(|(index, pane)| PaneDay {
            pane: index,
            kind: pane.kind,
            title: pane.name.clone(),
            state: card_state(pane.activity, pane.ended()),
            session_id: pane.agent_session.clone(),
            started: None,
        })
        .collect()
}

fn timeline(
    sessions: &[DaySession],
    now: i64,
    start: i64,
    theme: Theme,
    p: Palette,
) -> Column<'static, Msg> {
    let axis = day_axis(sessions, now, start);
    let layout = layout_lanes(sessions, axis, start);
    let mut rows = Column::new()
        .spacing(6)
        .push(axis_row(&axis, now, start, p));
    for lane in &layout.lanes {
        rows = rows.push(lane_row(lane, now, theme, p));
    }
    rows.push(footer(sessions, now, layout.hidden, p))
}

fn axis_row(axis: &DayAxis, now: i64, start: i64, p: Palette) -> Element<'static, Msg> {
    let mut track = Row::new().spacing(0).align_y(iced::Alignment::Center);
    let mut cursor = 0.0;
    for label in axis_labels(*axis, now, start) {
        let gap = units(label.percent) - cursor;
        if gap > 0.0 {
            track = track.push(Space::new().width(Length::FillPortion(gap as u16)));
        }
        let tone = if label.now { p.accent } else { p.text3 };
        track = track.push(
            container(text(label.text).size(10).color(tone)).width(Length::Fixed(LABEL_WIDTH)),
        );
        cursor = units(label.percent);
    }
    row![
        Space::new().width(Length::Fixed(NAME_WIDTH)),
        track.width(Length::Fill)
    ]
    .into()
}

fn lane_row(lane: &DayLane, now: i64, theme: Theme, p: Palette) -> Element<'static, Msg> {
    let name: Element<'static, Msg> = match lane.bars.first().map(|bar| &bar.session) {
        Some(lead) => name_cell(lead, lane.bars.len(), theme, p),
        None => Space::new().into(),
    };
    let mut track = Row::new().spacing(0).align_y(iced::Alignment::Center);
    let mut cursor = 0.0;
    for bar in &lane.bars {
        let gap = units(bar.left) - cursor;
        if gap > 0.0 {
            track = track.push(Space::new().width(Length::FillPortion(gap as u16)));
        }
        let width = units(bar.width).max(1.0);
        track = track.push(bar_view(&bar.session, now, width as u16, p));
        cursor = units(bar.left + bar.width);
    }
    let rest = TRACK_UNITS - cursor;
    if rest > 0.0 {
        track = track.push(Space::new().width(Length::FillPortion(rest as u16)));
    }
    row![
        container(name).width(Length::Fixed(NAME_WIDTH)),
        track.width(Length::Fill)
    ]
    .spacing(0)
    .align_y(iced::Alignment::Center)
    .into()
}

fn name_cell(lead: &DaySession, count: usize, theme: Theme, p: Palette) -> Element<'static, Msg> {
    let title = if count > 1 {
        format!("{} +{}", lead.title, count - 1)
    } else {
        lead.title.clone()
    };
    let content = row![
        mark_view(lead.kind, theme),
        text(title).size(12).color(p.text),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    match lead.pane {
        Some(pane) => button(content)
            .padding(2)
            .style(move |_, status| row_style(p, status, false))
            .on_press(Msg::HomeOpen(pane))
            .into(),
        None => content.into(),
    }
}

fn bar_view(session: &DaySession, now: i64, portion: u16, p: Palette) -> Element<'static, Msg> {
    let tone = tone_of(session.state, p);
    let fill = Color { a: TINT, ..tone };
    let label = bar_fact(session, now);
    let bar = container(text(label.clone()).size(10).color(p.text))
        .padding([2, 6])
        .width(Length::FillPortion(portion))
        .height(Length::Fixed(BAR_HEIGHT))
        .style(move |_| surface(fill, Some(rounded(tone))));
    match session.pane {
        Some(pane) => button(bar)
            .padding(0)
            .width(Length::FillPortion(portion))
            .style(move |_, status| row_style(p, status, false))
            .on_press(Msg::HomeOpen(pane))
            .into(),
        None => bar.into(),
    }
}

fn footer(sessions: &[DaySession], now: i64, hidden: usize, p: Palette) -> Element<'static, Msg> {
    let summary = day_footer(sessions, now);
    let words = footer_words(&summary);
    let waiting = if summary.waiting > 0 {
        format!(" · {} needs you", summary.waiting)
    } else {
        String::new()
    };
    let more = if hidden > 0 {
        format!("+{hidden} more")
    } else {
        String::new()
    };
    let legend = LEGEND
        .iter()
        .fold(Row::new().spacing(10), |list, (state, label)| {
            list.push(
                row![
                    container(Space::new())
                        .width(Length::Fixed(8.0))
                        .height(Length::Fixed(8.0))
                        .style(move |_| surface(tone_of(*state, p), None)),
                    text(*label).size(11).color(p.text3),
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            )
        });
    row![
        text(format!(
            "{} · {} · {}{waiting} {more}",
            words[0], words[1], words[2]
        ))
        .size(11)
        .color(p.text2),
        Space::new().width(Length::Fill),
        legend,
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

/// Percent of the track as track units, the integer scale a row of fill portions is built on.
fn units(percent: f64) -> f64 {
    (percent.clamp(0.0, 100.0) * TRACK_UNITS / 100.0).round()
}
