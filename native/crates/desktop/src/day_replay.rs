//! Turns the lines of the record back into one day: a lane per session, the sentences and the totals. Times are
//! never guessed; where nothing was recorded there is a gap.

use crate::day_record::{Entry, Stretch};
use chrono::{Local, TimeZone, Timelike};
use std::collections::HashMap;

const HOUR_MS: i64 = 3_600_000;
/// A rest shorter than this between two spells of work is part of the same work.
const SHORT_REST_MS: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub state: Stretch,
    pub from: i64,
    pub to: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    pub name: String,
    pub project: String,
    pub agent: String,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merge {
    pub at: i64,
    pub number: u64,
    pub title: String,
}

/// A sentence about one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub at: i64,
    pub words: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Day {
    /// The hours the lanes show.
    pub from: i64,
    pub to: i64,
    /// When the record was running.
    pub recorded: Vec<(i64, i64)>,
    pub lanes: Vec<Lane>,
    pub merges: Vec<Merge>,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub sessions: usize,
    pub working_ms: i64,
    pub waiting_ms: i64,
    pub finished: usize,
    pub merged: usize,
}

/// The lines as they are read: what is still open, and what has ended.
#[derive(Default)]
struct Reading {
    ids: HashMap<String, usize>,
    lanes: Vec<Lane>,
    open: Vec<Option<(Stretch, i64)>>,
    since: Option<i64>,
    recorded: Vec<(i64, i64)>,
    merges: Vec<Merge>,
    last: Option<i64>,
}

impl Reading {
    fn end(&mut self, lane: usize, at: i64) {
        if let Some((state, from)) = self.open[lane].take() {
            self.lanes[lane].spans.push(Span {
                state,
                from,
                to: at.max(from),
            });
        }
    }

    fn stop(&mut self, at: i64) {
        for lane in 0..self.lanes.len() {
            self.end(lane, at);
        }
        if let Some(from) = self.since.take() {
            self.recorded.push((from, at.max(from)));
        }
    }

    /// The clock was set back: what was written for later than now gives way.
    fn cut(&mut self, at: i64) {
        for lane in &mut self.lanes {
            lane.spans.retain(|span| span.from < at);
            for span in &mut lane.spans {
                span.to = span.to.min(at);
            }
        }
        for (_, from) in self.open.iter_mut().flatten() {
            *from = (*from).min(at);
        }
        self.recorded.retain(|(from, _)| *from < at);
        for (_, to) in &mut self.recorded {
            *to = (*to).min(at);
        }
        self.since = self.since.map(|from| from.min(at));
    }

    fn take(&mut self, entry: &Entry) {
        let at = entry.time();
        if self.last.is_some_and(|last| at < last) {
            self.cut(at);
        }
        match entry {
            Entry::Open { .. } => {
                self.stop(self.last.unwrap_or(at).min(at));
                self.since = Some(at);
            }
            Entry::Close { .. } => self.stop(at),
            Entry::State {
                id,
                s,
                name,
                project,
                agent,
                ..
            } => {
                self.since.get_or_insert(at);
                let lane = *self.ids.entry(id.clone()).or_insert(self.lanes.len());
                if lane == self.lanes.len() {
                    self.lanes.push(Lane {
                        name: String::new(),
                        project: String::new(),
                        agent: String::new(),
                        spans: Vec::new(),
                    });
                    self.open.push(None);
                }
                self.lanes[lane].name.clone_from(name);
                self.lanes[lane].project.clone_from(project);
                self.lanes[lane].agent.clone_from(agent);
                if self.open[lane].is_none_or(|(state, _)| state != *s) {
                    self.end(lane, at);
                    self.open[lane] = Some((*s, at));
                }
            }
            Entry::End { id, .. } => {
                if let Some(lane) = self.ids.get(id).copied() {
                    self.end(lane, at);
                }
            }
            Entry::Merge { number, title, .. } => {
                self.since.get_or_insert(at);
                let known = |m: &Merge| m.number == *number && m.title == *title;
                if !self.merges.iter().any(known) {
                    self.merges.push(Merge {
                        at,
                        number: *number,
                        title: title.clone(),
                    });
                }
            }
        }
        self.last = Some(at);
    }
}

/// Joins what was cut into pieces: the same state carried on, and short rests between work.
fn joined(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for span in spans {
        match out.as_mut_slice() {
            [.., before] if before.to == span.from && before.state == span.state => {
                before.to = span.to;
            }
            [.., work, rest]
                if span.state == Stretch::Working
                    && work.state == Stretch::Working
                    && rest.state == Stretch::Finished
                    && work.to == rest.from
                    && rest.to == span.from
                    && rest.to - rest.from < SHORT_REST_MS =>
            {
                work.to = span.to;
                out.pop();
            }
            _ => out.push(span),
        }
    }
    out
}

fn hour(at: i64) -> i64 {
    let past = Local.timestamp_millis_opt(at).single().map_or(0, |time| {
        i64::from(time.minute() * 60 + time.second()) * 1000
            + i64::from(time.timestamp_subsec_millis())
    });
    at - past
}

/// Whole hours round what was recorded, at least one.
fn axis(recorded: &[(i64, i64)], start: i64, end: i64) -> (i64, i64) {
    let first = recorded.iter().map(|(from, _)| *from).min();
    let last = recorded.iter().map(|(_, to)| *to).max();
    let (Some(first), Some(last)) = (first, last) else {
        return (start, end);
    };
    let from = hour(first).max(start);
    let top = hour(last);
    let top = if top == last { top } else { top + HOUR_MS };
    (from, top.max(from + HOUR_MS).min(end))
}

/// "under 1 min", "48 min", "2 h 5 min".
pub fn length(ms: i64) -> String {
    let minutes = ms / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "under 1 min".to_string(),
        (0, rest) => format!("{rest} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, rest) => format!("{hours} h {rest} min"),
    }
}

fn marks(lanes: &[Lane], merges: &[Merge], over: bool) -> Vec<Mark> {
    let mut marks = Vec::new();
    for lane in lanes {
        let name = &lane.name;
        for (index, span) in lane.spans.iter().enumerate() {
            let before = index
                .checked_sub(1)
                .map(|i| lane.spans[i])
                .filter(|before| before.to == span.from);
            let mut say = |words: String| {
                marks.push(Mark {
                    at: span.from,
                    words,
                });
            };
            match (before.map(|b| b.state), span.state) {
                (_, Stretch::Needs) => say(format!("{name} asked you something")),
                (Some(Stretch::Needs), Stretch::Working) => {
                    let took = before.map_or(0, |b| b.to - b.from);
                    say(format!("You answered {name} after {}", length(took)));
                }
                (Some(Stretch::Working | Stretch::Needs), Stretch::Finished) => {
                    say(format!("{name} finished"));
                }
                _ => {}
            }
        }
    }
    marks.extend(merges.iter().map(|merge| Mark {
        at: merge.at,
        words: format!("Pull request {} merged", merge.number),
    }));
    marks.sort_by_key(|mark| mark.at);
    let busy = |lane: &Lane| {
        lane.spans
            .last()
            .is_some_and(|s| matches!(s.state, Stretch::Working | Stretch::Needs))
    };
    if let Some(last) = marks.last_mut() {
        if over && last.words.ends_with(" finished") && !lanes.iter().any(busy) {
            last.words.push_str(". The day is done");
        }
    }
    marks
}

/// The day between `start` and `end`. `live` is the time now while the record still runs; without it, what was
/// left open ends at the last line.
pub fn replay(entries: &[Entry], start: i64, end: i64, live: Option<i64>) -> Day {
    let mut reading = Reading::default();
    for entry in entries {
        reading.take(entry);
    }
    if let Some(last) = reading.last {
        reading.stop(live.map_or(last, |now| now.max(last)));
    }
    let clip = |from: i64, to: i64| {
        let (from, to) = (from.max(start), to.min(end));
        (to > from).then_some((from, to))
    };
    let lanes: Vec<Lane> = reading
        .lanes
        .into_iter()
        .filter_map(|lane| {
            let spans = lane.spans.iter().filter_map(|span| {
                clip(span.from, span.to).map(|(from, to)| Span { from, to, ..*span })
            });
            let spans = joined(spans.collect());
            (!spans.is_empty()).then_some(Lane { spans, ..lane })
        })
        .collect();
    let mut recorded: Vec<(i64, i64)> = reading
        .recorded
        .into_iter()
        .filter_map(|(from, to)| clip(from, to))
        .collect();
    recorded.sort_unstable();
    let mut merges = reading.merges;
    merges.retain(|merge| merge.at >= start && merge.at < end);
    let (from, to) = axis(&recorded, start, end);
    let marks = marks(&lanes, &merges, live.is_none_or(|now| now >= end));
    Day {
        from,
        to,
        recorded,
        lanes,
        merges,
        marks,
    }
}

impl Lane {
    /// How the session stood at a moment.
    pub fn state_at(&self, at: i64) -> Option<Stretch> {
        let span = self.spans.iter().rev().find(|span| span.from <= at)?;
        (at <= span.to).then_some(span.state)
    }

    /// The words under its name at a moment.
    pub fn word_at(&self, at: i64, day: &Day) -> &'static str {
        match self.state_at(at) {
            Some(Stretch::Working) => "working",
            Some(Stretch::Needs) => "needs you",
            Some(Stretch::Finished) => "finished",
            Some(Stretch::Resting) => "resting",
            None if !day.recorded_at(at) => "not recorded",
            None if self.spans.first().is_some_and(|s| at < s.from) => "not started",
            None => "closed",
        }
    }
}

impl Day {
    pub fn recorded_at(&self, at: i64) -> bool {
        self.recorded
            .iter()
            .any(|(from, to)| *from <= at && at <= *to)
    }

    /// Whether part of the hours shown between the first and last line has no record.
    pub fn has_gaps(&self) -> bool {
        self.recorded.windows(2).any(|pair| pair[1].0 > pair[0].1)
    }

    /// What happened last by this moment.
    pub fn said(&self, at: i64) -> &str {
        if let Some(mark) = self.marks.iter().rev().find(|mark| mark.at <= at) {
            return &mark.words;
        }
        let started = |lane: &Lane| lane.spans.first().is_some_and(|s| s.from <= at);
        if self.lanes.iter().any(started) {
            "The first agent sits down"
        } else {
            "Nobody has started yet"
        }
    }

    pub fn totals(&self) -> Totals {
        let spent = |wanted: Stretch| {
            let spans = self.lanes.iter().flat_map(|lane| &lane.spans);
            spans
                .filter(|span| span.state == wanted)
                .map(|span| span.to - span.from)
                .sum()
        };
        let finished = |lane: &&Lane| {
            lane.spans
                .last()
                .is_some_and(|s| s.state == Stretch::Finished)
        };
        Totals {
            sessions: self.lanes.len(),
            working_ms: spent(Stretch::Working),
            waiting_ms: spent(Stretch::Needs),
            finished: self.lanes.iter().filter(finished).count(),
            merged: self.merges.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 100_000 * HOUR_MS;
    const END: i64 = START + 24 * HOUR_MS;

    fn at(minutes: i64) -> i64 {
        START + minutes * 60_000
    }

    fn state(minutes: i64, s: Stretch) -> Entry {
        Entry::State {
            t: at(minutes),
            id: "1".into(),
            s,
            name: "Checkout bug".into(),
            project: "shop".into(),
            agent: "claude".into(),
        }
    }

    fn span(state: Stretch, from: i64, to: i64) -> Span {
        Span {
            state,
            from: at(from),
            to: at(to),
        }
    }

    #[test]
    fn time_while_the_app_was_closed_stays_a_gap() {
        let entries = [
            Entry::Open { t: at(60) },
            state(60, Stretch::Working),
            state(90, Stretch::Needs),
            // No goodbye: the app died, and came back later.
            Entry::Open { t: at(300) },
            state(300, Stretch::Working),
            state(320, Stretch::Finished),
            Entry::Close { t: at(330) },
        ];
        let day = replay(&entries, START, END, None);
        assert_eq!(day.recorded, [(at(60), at(90)), (at(300), at(330))]);
        assert!(day.has_gaps());
        let lane = &day.lanes[0];
        assert_eq!(lane.state_at(at(200)), None);
        assert_eq!(lane.word_at(at(200), &day), "not recorded");
        assert_eq!(day.totals().working_ms, 50 * 60_000);
        assert_eq!(day.totals().finished, 1);
    }

    #[test]
    fn a_session_working_over_midnight_is_one_stretch() {
        let entries = [
            Entry::Open { t: at(-30) },
            state(-30, Stretch::Working),
            // The new day's file starts with what stands then.
            state(1, Stretch::Working),
            state(40, Stretch::Finished),
        ];
        let day = replay(&entries, START, END, Some(at(60)));
        assert_eq!(
            day.lanes[0].spans,
            [
                span(Stretch::Working, 0, 40),
                span(Stretch::Finished, 40, 60)
            ]
        );
        assert_eq!(day.said(at(50)), "Checkout bug finished");
    }

    #[test]
    fn a_clock_set_back_leaves_no_overlap() {
        let entries = [
            Entry::Open { t: at(60) },
            state(60, Stretch::Working),
            state(120, Stretch::Needs),
            state(90, Stretch::Working),
            state(100, Stretch::Finished),
        ];
        let day = replay(&entries, START, END, None);
        assert_eq!(day.lanes[0].spans, [span(Stretch::Working, 60, 100)]);
    }
}
