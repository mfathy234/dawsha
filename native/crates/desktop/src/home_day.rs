//! Home's day timeline: each of today's sessions as a bar across the hours of the day, and sessions that do not overlap
//! share a lane. Pure: the axis, the bar positions and the footer are worked out here and the view only draws them.

use crate::home::{span_text, CardState};
use crate::pane::Kind;
use chrono::{Local, TimeZone, Timelike};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::WorkItem;

const HOUR_MS: i64 = 3_600_000;
const SHORTEST_MS: i64 = 300_000;
/// Percent of the track a bar needs to hold its chip.
const MIN_BAR: f64 = 14.0;
/// The most lanes the timeline draws; sessions beyond them are counted as hidden.
pub const MAX_LANES: usize = 5;
const DEFAULT_FROM: f64 = 8.0;
const DEFAULT_TO: f64 = 22.0;
const MIN_SPAN: f64 = 6.0;

/// One session on the timeline: a live pane (with its index in the window's list) or a session that has finished today.
#[derive(Clone, Debug, PartialEq)]
pub struct DaySession {
    pub pane: Option<usize>,
    pub kind: Kind,
    pub title: String,
    pub state: CardState,
    pub start: i64,
    pub end: i64,
}

/// A live pane as the timeline reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneDay {
    pub pane: usize,
    pub kind: Kind,
    pub title: String,
    pub state: CardState,
    /// The agent session the pane runs, once matched.
    pub session_id: Option<String>,
    /// When the pane's session was seen starting, in Unix milliseconds, when known.
    pub started: Option<i64>,
}

/// A session from today's work report, read for the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct RecapDay {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub started: i64,
    pub ended: i64,
}

/// A finished session from today's work report, as the timeline reads it.
pub fn recap_day(item: &WorkItem) -> RecapDay {
    RecapDay {
        id: item.id.clone(),
        kind: kind_of(item.agent),
        title: item.title.clone(),
        started: item.started_at,
        ended: item.ended_at,
    }
}

fn kind_of(agent: Agent) -> Kind {
    match agent {
        Agent::Claude => Kind::Claude,
        Agent::Codex => Kind::Codex,
        Agent::Agy => Kind::Antigravity,
    }
}

/// The hours the axis covers, in whole hours of the local day, with `to` after `from`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayAxis {
    pub from: f64,
    pub to: f64,
}

/// One hour label on the axis, placed at `percent` along the track.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisLabel {
    pub percent: f64,
    pub text: String,
    pub now: bool,
}

/// One bar on a lane, placed in percent of the track.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneBar {
    pub session: DaySession,
    pub left: f64,
    pub width: f64,
}

/// The bars of one lane, in the order they start.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DayLane {
    pub bars: Vec<LaneBar>,
}

/// The lanes and how many sessions did not fit.
#[derive(Clone, Debug, PartialEq)]
pub struct DayLayout {
    pub lanes: Vec<DayLane>,
    pub hidden: usize,
}

/// The footer's counts: sessions, the active time up to now and how many wait for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayFooter {
    pub sessions: usize,
    pub active_ms: i64,
    pub waiting: usize,
}

/// The local midnight that starts the day `now` falls on, in Unix milliseconds.
pub fn day_start(now: i64) -> i64 {
    let date = Local.timestamp_millis_opt(now).single();
    let midnight = date
        .and_then(|at| at.with_hour(0))
        .and_then(|at| at.with_minute(0))
        .and_then(|at| at.with_second(0))
        .and_then(|at| at.with_nanosecond(0));
    midnight.map_or(now, |at| at.timestamp_millis())
}

/// The state of a session on the timeline, the same words the cards use.
pub fn bar_label(state: CardState) -> &'static str {
    match state {
        CardState::Needs => "needs you",
        CardState::Working => "working",
        CardState::Idle => "idle",
        CardState::Done => "done",
    }
}

/// Today's sessions for the timeline: finished sessions from the report (unless a live pane runs them) and the live
/// panes. Finished sessions that ended before today are left out.
pub fn day_sessions(
    panes: &[PaneDay],
    recap: &[RecapDay],
    now: i64,
    day_start: i64,
) -> Vec<DaySession> {
    let mut seen = std::collections::HashSet::new();
    let finished = recap
        .iter()
        .filter(|item| item.ended >= day_start)
        .filter(|item| seen.insert(item.id.as_str()))
        .filter(|item| {
            !panes
                .iter()
                .any(|pane| pane.session_id.as_deref() == Some(item.id.as_str()))
        })
        .map(|item| DaySession {
            pane: None,
            kind: item.kind,
            title: item.title.clone(),
            state: CardState::Done,
            start: day_start.max(item.started),
            end: item.ended.max(item.started + SHORTEST_MS),
        });
    let ids: Vec<_> = panes
        .iter()
        .map(|pane| (pane.session_id.as_deref(), pane.state != CardState::Done))
        .collect();
    let shown = panes.iter().zip(crate::home::one_per_session(&ids));
    let live = shown.filter(|(_, kept)| *kept).map(|(pane, _)| {
        let matched = recap
            .iter()
            .find(|item| pane.session_id.as_deref() == Some(item.id.as_str()));
        let first = [pane.started, matched.map(|item| item.started)]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(now);
        let start = day_start.max(first);
        DaySession {
            pane: Some(pane.pane),
            kind: pane.kind,
            title: pane.title.clone(),
            state: pane.state,
            start,
            end: now.max(start + SHORTEST_MS),
        }
    });
    finished.chain(live).collect()
}

fn hour_of(at: i64) -> f64 {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map_or(0.0, |local| {
            f64::from(local.hour()) + f64::from(local.minute()) / 60.0
        })
}

fn hours_since(at: i64, day_start: i64) -> f64 {
    (at - day_start) as f64 / HOUR_MS as f64
}

/// The axis: from 08 (or earlier when a session started earlier) to 22 (or later when a session runs later or it is
/// past that hour), and at least six hours wide.
pub fn day_axis(sessions: &[DaySession], now: i64, day_start: i64) -> DayAxis {
    let from = sessions.iter().fold(DEFAULT_FROM, |low, item| {
        low.min(hours_since(item.start, day_start).max(0.0).floor())
    });
    let mut to = DEFAULT_TO.max(hour_of(now).ceil() + 1.0);
    for item in sessions {
        to = to.max(hours_since(item.end, day_start).min(24.0).ceil());
    }
    let from = from.max(0.0);
    let to = to.min(24.0);
    DayAxis {
        from,
        to: if to - from < MIN_SPAN {
            from + MIN_SPAN
        } else {
            to
        },
    }
}

/// A moment's position along the axis in percent, kept between 0 and 100.
pub fn axis_percent(at: i64, day_start: i64, axis: DayAxis) -> f64 {
    let hours = hours_since(at, day_start);
    (((hours - axis.from) / (axis.to - axis.from)) * 100.0).clamp(0.0, 100.0)
}

fn pad(value: u32) -> String {
    format!("{value:02}")
}

/// How near the current time an hour is left out, in percent: closer, the time would cover it on a narrow card.
const CHIP_ROOM: f64 = 12.0;

/// Hour labels every two or four hours, plus the current time; hour labels that would touch the current time go.
pub fn axis_labels(axis: DayAxis, now: i64, day_start: i64) -> Vec<AxisLabel> {
    let span = axis.to - axis.from;
    let step = if span > 14.0 { 4 } else { 2 };
    let mut labels = Vec::new();
    let mut hour = axis.from as u32;
    while f64::from(hour) <= axis.to {
        labels.push(AxisLabel {
            percent: (f64::from(hour) - axis.from) / span * 100.0,
            text: pad(hour % 24),
            now: false,
        });
        hour += step;
    }
    let now_percent = axis_percent(now, day_start, axis);
    let mut kept: Vec<AxisLabel> = labels
        .into_iter()
        .filter(|label| (label.percent - now_percent).abs() > CHIP_ROOM)
        .collect();
    let clock = clock_text(now);
    kept.push(AxisLabel {
        percent: now_percent,
        text: clock,
        now: true,
    });
    kept.sort_by(|a, b| a.percent.total_cmp(&b.percent));
    kept
}

/// The local time as "HH:MM".
pub fn clock_text(at: i64) -> String {
    Local
        .timestamp_millis_opt(at)
        .single()
        .map_or_else(String::new, |local| {
            format!("{}:{}", pad(local.hour()), pad(local.minute()))
        })
}

fn lane_end(bar: &LaneBar) -> f64 {
    bar.left + bar.width
}

/// Sessions that do not overlap share a lane, so a quiet day takes few rows; sessions past [`MAX_LANES`] are hidden.
pub fn layout_lanes(sessions: &[DaySession], axis: DayAxis, day_start: i64) -> DayLayout {
    let mut sorted: Vec<&DaySession> = sessions.iter().collect();
    sorted.sort_by_key(|item| item.start);
    let mut lanes: Vec<DayLane> = Vec::new();
    let mut hidden = 0;
    for session in sorted {
        let from = axis_percent(session.start, day_start, axis);
        let width = (axis_percent(session.end, day_start, axis) - from).clamp(MIN_BAR, 100.0);
        let left = from.min(100.0 - width);
        let bar = LaneBar {
            session: session.clone(),
            left,
            width,
        };
        let open = lanes.iter().position(|lane| {
            lane.bars
                .last()
                .is_none_or(|last| lane_end(last) + 1.0 <= bar.left)
        });
        match open {
            Some(index) => lanes[index].bars.push(bar),
            None if lanes.len() < MAX_LANES => lanes.push(DayLane { bars: vec![bar] }),
            None => hidden += 1,
        }
    }
    if lanes.is_empty() {
        lanes.push(DayLane::default());
    }
    DayLayout { lanes, hidden }
}

/// The footer's counts for the sessions as of `now`.
pub fn day_footer(sessions: &[DaySession], now: i64) -> DayFooter {
    DayFooter {
        sessions: sessions.len(),
        active_ms: sessions
            .iter()
            .map(|item| (item.end.min(now) - item.start).max(0))
            .sum(),
        waiting: sessions
            .iter()
            .filter(|item| item.state == CardState::Needs)
            .count(),
    }
}

/// The footer's words: "3 sessions", "2h 05m active", "1 waiting".
pub fn footer_words(footer: &DayFooter) -> [String; 3] {
    let plural = if footer.sessions == 1 { "" } else { "s" };
    [
        format!("{} session{plural}", footer.sessions),
        format!("{} active", span_text(footer.active_ms)),
        format!("{} waiting", footer.waiting),
    ]
}

/// The bar's chip: "needs you" for a session that waits, otherwise its state and span, such as "working · 42m".
pub fn bar_fact(session: &DaySession, now: i64) -> String {
    if session.state == CardState::Needs {
        return bar_label(CardState::Needs).to_string();
    }
    let span = (session.end.min(now) - session.start).max(0);
    if span < 60_000 {
        // Just started, or its start is not known: a time would say nothing or be wrong.
        return bar_label(session.state).to_string();
    }
    format!("{} · {}", bar_label(session.state), span_text(span))
}
