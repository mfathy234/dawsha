//! The Your day card on Home: today's sessions as bars across the hours of the day, one lane per run of sessions that
//! do not overlap, with the footer's counts and the legend.

use crate::app::{App, HomeBoardMsg, HomeCardMsg, Msg};
use crate::home::{CardGroups, CardState};
use crate::home_day::{
    axis_labels, axis_percent, bar_fact, bar_label, day_axis, day_footer, day_sessions, day_start,
    footer_words, layout_lanes, DayAxis, DayLane, DaySession, PaneDay,
};
use crate::pane::Kind;
use crate::services::now_millis;
use crate::settings::Theme;
use crate::theme::Palette;
use crate::ui::placed::{track, TrackSpot};
use crate::ui::{self, dash, Ink, Look, Role, Tone};
use chrono::Local;
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Element, Length};

use super::home_marks::agent_mark;

const LANE_HEIGHT: f32 = 40.0;
const LEGEND: [(dash::BarState, &str); 4] = [
    (dash::BarState::Done, "Done"),
    (dash::BarState::Working, "Working"),
    (dash::BarState::Needs, "Needs you"),
    (dash::BarState::Idle, "Idle"),
];
const AGENTS: [(Option<Kind>, &str); 4] = [
    (None, "All agents"),
    (Some(Kind::Claude), "Claude Code"),
    (Some(Kind::Codex), "Codex"),
    (Some(Kind::Antigravity), "Antigravity"),
];

fn agent_words(agent: Option<Kind>) -> &'static str {
    AGENTS
        .iter()
        .find(|(kind, _)| *kind == agent)
        .map_or("All agents", |(_, words)| words)
}

fn bar_state(state: CardState) -> dash::BarState {
    match state {
        CardState::Done => dash::BarState::Done,
        CardState::Working => dash::BarState::Working,
        CardState::Needs => dash::BarState::Needs,
        CardState::Idle => dash::BarState::Idle,
    }
}

/// The date chip and the agent filter in the card's head.
pub(super) fn day_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    let agent = app.home.board.day_agent;
    let open = app.home.board.day_menu;
    let chip: Element<'static, Msg> =
        ui::chip(&look, Tone::Neutral, format!("{} ▾", agent_words(agent)))
            .on_press(Msg::HomeBoard(HomeBoardMsg::DayMenu(!open)))
            .into();
    let menu = open.then(|| {
        let items = AGENTS
            .iter()
            .map(|(kind, words)| {
                ui::menu_item(
                    &look,
                    ui::Lead::None,
                    *words,
                    None,
                    *kind == agent,
                    Some(Msg::HomeBoard(HomeBoardMsg::DayAgent(*kind))),
                )
            })
            .collect();
        ui::menu(&look, 180.0, items)
    });
    vec![
        ui::chip(
            &look,
            Tone::Neutral,
            format!("{} · Today", Local::now().format("%-d %a")),
        )
        .into(),
        ui::anchored(chip, menu, Msg::HomeBoard(HomeBoardMsg::DayMenu(false))),
    ]
}

/// How many sessions today has; none before they were read.
pub(super) fn day_count(app: &App) -> Option<usize> {
    day_progress(app).map(|(_, total)| total)
}

/// How many of today's sessions are done, and how many there are; none before they were read.
pub(super) fn day_progress(app: &App) -> Option<(usize, usize)> {
    let now = now_millis();
    let read = app.home.day_error.is_none() && app.home.recap.is_some();
    read.then(|| {
        let sessions = day_sessions(&pane_days(app), &app.home.day, now, day_start(now));
        let done = sessions.iter().filter(|s| s.state == CardState::Done);
        (done.count(), sessions.len())
    })
}

pub(super) fn day_body(
    app: &App,
    groups: &CardGroups,
    height: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let now = now_millis();
    let start = day_start(now);
    let panes = pane_days(app);
    let mut sessions = day_sessions(&panes, &app.home.day, now, start);
    let agent = app.home.board.day_agent;
    sessions.retain(|session| agent.is_none_or(|kind| session.kind == kind));
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(error) = &app.home.day_error {
        body = body.push(ui::card_failed(
            &look,
            error.clone(),
            Msg::HomeCard(HomeCardMsg::Reload),
        ));
    }
    if sessions.is_empty() {
        if app.home.day_error.is_none() {
            body = body.push(if app.home.recap.is_none() {
                ui::card_loading(&look, ui::Shape::Lines)
            } else {
                match agent {
                    None => super::home_quiet::with_past(
                        app,
                        groups,
                        "day",
                        "No sessions yet today.",
                        height,
                        p,
                    ),
                    Some(_) => {
                        ui::empty_line(&look, format!("No {} sessions today.", agent_words(agent)))
                    }
                }
            });
        }
    } else {
        body = body.push(timeline(sessions, now, start, app.settings.theme, p));
    }
    container(body)
        .padding([0.0, ui::tokens::SP4])
        .height(Length::Fill)
        .into()
}

fn pane_days(app: &App) -> Vec<PaneDay> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some() && pane.mine.snooze.is_none())
        .map(|(index, pane)| PaneDay {
            pane: index,
            kind: pane.kind,
            title: pane.name.clone(),
            state: app.card_state(pane),
            session_id: pane.agent_session.clone(),
            started: pane
                .launch
                .as_ref()
                .and_then(|launch| i64::try_from(launch.started_at).ok())
                .filter(|at| *at > 0),
        })
        .collect()
}

/// The narrowest a bar is drawn.
const BAR_LEAST: f32 = 18.0;
/// Between a lane's name and its track.
const LANE_GAP: f32 = 10.0;

fn name_width(width: f32) -> f32 {
    (width * 0.3).clamp(110.0, 220.0)
}

/// The axis, the lanes spread over the card's height and the footer at its bottom.
fn timeline(
    sessions: Vec<DaySession>,
    now: i64,
    start: i64,
    theme: Theme,
    p: Palette,
) -> Element<'static, Msg> {
    iced::widget::responsive(move |size| {
        let names = name_width(size.width);
        let axis = day_axis(&sessions, now, start);
        let layout = layout_lanes(&sessions, axis, start);
        let mut lanes = Column::new()
            .push(Space::new().height(Length::Fill))
            .spacing(0);
        let track = (size.width - names - LANE_GAP).max(0.0);
        for lane in &layout.lanes {
            lanes = lanes
                .push(lane_row(lane, axis, now, start, (names, track), theme, p))
                .push(Space::new().height(Length::Fill));
        }
        column![
            axis_row(axis, now, start, names, p),
            lanes.height(Length::Fill),
            ui::seam(&Look::new(p)),
            footer(&sessions, now, layout.hidden, size.width, p),
        ]
        .spacing(ui::tokens::SP2)
        .padding(iced::Padding {
            bottom: ui::tokens::SP3,
            ..iced::Padding::ZERO
        })
        .into()
    })
    .into()
}

fn share(percent: f64) -> f32 {
    (percent / 100.0).clamp(0.0, 1.0) as f32
}

fn axis_row(axis: DayAxis, now: i64, start: i64, names: f32, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let marks = axis_labels(axis, now, start)
        .into_iter()
        .map(|label| {
            let at = share(label.percent);
            let anchor = if at <= 0.01 {
                0.0
            } else if at >= 0.99 {
                1.0
            } else {
                0.5
            };
            let words: Element<'static, Msg> = if label.now {
                dash::now_chip(&look, label.text)
            } else {
                ui::line(&look, Role::Caption, Ink::Text3, label.text).into()
            };
            (
                TrackSpot {
                    at,
                    width: None,
                    anchor,
                },
                words,
            )
        })
        .collect();
    row![Space::new().width(Length::Fixed(names)), track(24.0, marks)]
        .spacing(10)
        .into()
}

fn lane_row(
    lane: &DayLane,
    axis: DayAxis,
    now: i64,
    start: i64,
    (names, track): (f32, f32),
    theme: Theme,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let name: Element<'static, Msg> = match lane.bars.first().map(|bar| &bar.session) {
        Some(lead) => name_cell(lead, lane.bars.len(), theme, p),
        None => Space::new().into(),
    };
    let bars = lane
        .bars
        .iter()
        .map(|bar| {
            let session = &bar.session;
            // No bar passes "now", though the shortest one is stretched to be seen.
            let present = axis_percent(now, start, axis);
            let end = (bar.left + bar.width).min(present);
            let least = f64::from(BAR_LEAST / track.max(1.0)) * 100.0;
            let left = bar.left.min(end - least).max(0.0);
            let words = fitting(session, now, share(end - left) * track);
            (
                TrackSpot {
                    at: share(left),
                    width: Some(share(end - left)),
                    anchor: 0.0,
                },
                dash::day_bar(
                    &look,
                    bar_state(session.state),
                    words,
                    session.pane.map(Msg::HomeOpen),
                ),
            )
        })
        .collect();
    row![
        container(name).width(Length::Fixed(names)),
        dash::day_lane(
            &look,
            LANE_HEIGHT,
            share(axis_percent(now, start, axis)),
            bars
        )
    ]
    .spacing(LANE_GAP)
    .align_y(iced::Alignment::Center)
    .into()
}

/// The bar's state and time, the state alone, or nothing: a cut time reads as another one.
fn fitting(session: &DaySession, now: i64, room: f32) -> String {
    let fits =
        |words: &str| ui::text_width(words, Role::Caption, None) + 2.0 * ui::tokens::SP2 <= room;
    let fact = bar_fact(session, now);
    if fits(&fact) {
        return fact;
    }
    let state = bar_label(session.state);
    if fits(state) {
        state.to_string()
    } else {
        String::new()
    }
}

fn name_cell(lead: &DaySession, count: usize, theme: Theme, p: Palette) -> Element<'static, Msg> {
    let title = if count > 1 {
        format!("{} +{}", lead.title, count - 1)
    } else {
        lead.title.clone()
    };
    let look = Look::new(p);
    let content = row![
        agent_mark(&look, lead.kind, theme),
        ui::fill_line(&look, Role::Label, Ink::Text, title)
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut area = iced::widget::mouse_area(content);
    if let Some(pane) = lead.pane {
        area = area
            .on_press(Msg::HomeOpen(pane))
            .interaction(iced::mouse::Interaction::Pointer);
        return ui::focus::stop(area)
            .press(move || vec![Msg::HomeOpen(pane)])
            .into();
    }
    area.into()
}

fn footer(
    sessions: &[DaySession],
    now: i64,
    hidden: usize,
    width: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let summary = day_footer(sessions, now);
    let words = footer_words(&summary);
    let mut facts = format!("{}   {}   {}", words[0], words[1], words[2]);
    if summary.waiting > 0 {
        facts.push_str(&format!(" · {} needs you", summary.waiting));
    }
    if hidden > 0 {
        facts.push_str(&format!("   +{hidden} more"));
    }
    let look = Look::new(p);
    let legend = LEGEND.iter().fold(
        Row::new().spacing(ui::tokens::SP3),
        |list, (state, label)| {
            list.push(
                row![
                    dash::legend_dot(&look, *state),
                    ui::line(&look, Role::Secondary, Ink::Text3, *label),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            )
        },
    );
    let facts = ui::fill_line(&look, Role::Secondary, Ink::Text3, facts);
    if width >= 560.0 {
        row![facts, legend]
            .spacing(ui::tokens::SP3)
            .align_y(iced::Alignment::Center)
            .into()
    } else {
        column![facts, legend].spacing(ui::tokens::SP1).into()
    }
}
