//! "The day in 30 seconds": keeps the record as sessions change, and plays a day of it back.

use super::prefs::change_settings;
use super::{sidebar_data, App, Msg};
use crate::day_record::{self, Entry, Stretch};
use crate::day_replay::{replay, Day};
use crate::day_writer::Writer;
use crate::frame::model::State;
use crate::services::now_millis;
use chrono::NaiveDate;
use iced::Task;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// How long a day takes to play.
const PLAYS_FOR: f64 = 30.0;
/// The most one picture moves the playhead on, in seconds, so a pause of the window is not jumped over.
const STEP_MOST: f64 = 0.1;
/// Longer than this between two looks, and nothing is known about the time between: the PC slept.
const UNSEEN_MS: i64 = 120_000;
/// How often the open day is read again while it still runs.
const AGAIN_MS: i64 = 5_000;

/// A session as it was last written down.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Known {
    stretch: Stretch,
    name: String,
    project: String,
    agent: &'static str,
}

/// The days that have a file, the newest first, and the one asked for.
pub type Loaded = Result<(Vec<NaiveDate>, Day), String>;

#[derive(Debug, Default)]
pub struct DayState {
    writer: Option<Writer>,
    broken: bool,
    recording: bool,
    known: HashMap<String, Known>,
    seen_at: Option<i64>,
    date: Option<NaiveDate>,
    /// The pull request Dawsha is merging for the person.
    pub(super) merging: Option<(u64, String)>,
    pub open: bool,
    pub ask_delete: bool,
    pub shown: Option<NaiveDate>,
    pub days: Vec<NaiveDate>,
    pub day: Option<Day>,
    pub error: Option<String>,
    /// Where the playhead stands.
    pub at: i64,
    pub playing: bool,
    frame: Option<Instant>,
    request: u64,
    read_at: i64,
    loading: bool,
}

impl DayState {
    /// Whether the playhead moves, so the window is drawn for it.
    pub fn moving(&self) -> bool {
        self.open && self.playing
    }
}

#[derive(Debug, Clone)]
pub enum DayMsg {
    Open,
    Close,
    Pick(NaiveDate),
    Loaded(u64, Loaded),
    Toggle,
    /// The playhead was dragged, in seconds from the first hour shown.
    Seek(f64),
    Frame(Instant),
    /// Recording was switched on or off.
    Record(bool),
    AskDelete,
    Keep,
    Delete,
    /// The picture of the office was touched; it only shows.
    Scene,
}

fn folder(app: &App) -> Option<PathBuf> {
    let data = app.notification_folder.as_ref()?;
    Some(data.join(day_record::FOLDER))
}

fn writer(app: &mut App) -> Option<&Writer> {
    if app.day_play.writer.is_none() && !app.day_play.broken {
        match Writer::start(folder(app)?) {
            Ok(writer) => app.day_play.writer = Some(writer),
            Err(error) => {
                app.day_play.broken = true;
                app.status = format!("Could not keep the day record: {error}");
            }
        }
    }
    app.day_play.writer.as_ref()
}

fn write(app: &mut App, date: NaiveDate, entries: Vec<Entry>) {
    if entries.is_empty() {
        return;
    }
    if let Some(writer) = writer(app) {
        writer.append(date, entries);
    }
}

/// How a session stands for the record, from the state the sidebar shows. A session that rests after working
/// has finished, whether or not the person was looking.
fn stretch(state: State, before: Option<Stretch>) -> Option<Stretch> {
    Some(match state {
        State::Needs => Stretch::Needs,
        State::Working => Stretch::Working,
        State::Done => Stretch::Finished,
        State::Idle => match before {
            Some(Stretch::Working | Stretch::Finished) => Stretch::Finished,
            _ => Stretch::Resting,
        },
        State::Exited => return None,
    })
}

/// The agent sessions that are open now.
fn now_open(app: &App) -> HashMap<String, Known> {
    let projects = sidebar_data::projects(app);
    let sessions = sidebar_data::sessions(app);
    sessions
        .into_iter()
        .filter_map(|session| {
            let pane = app.panes.get(session.pane)?;
            let agent = pane.kind.agent()?;
            let started = pane.launch.as_ref().map_or(0, |launch| launch.started_at);
            let key = format!("{}-{started}", session.id);
            let before = app.day_play.known.get(&key).map(|known| known.stretch);
            let project = projects.iter().find(|p| p.id == session.project);
            let known = Known {
                stretch: stretch(session.state, before)?,
                name: session.title,
                project: project.map(|p| p.name.clone()).unwrap_or_default(),
                agent,
            };
            Some((key, known))
        })
        .collect()
}

/// The lines that say what changed; with `all`, every open session, as a new file starts with.
fn changes(
    before: &HashMap<String, Known>,
    now: &HashMap<String, Known>,
    all: bool,
    t: i64,
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = now
        .iter()
        .filter(|(key, known)| all || before.get(*key) != Some(*known))
        .map(|(key, known)| Entry::State {
            t,
            id: key.clone(),
            s: known.stretch,
            name: known.name.clone(),
            project: known.project.clone(),
            agent: known.agent.to_string(),
        })
        .collect();
    let gone = before.keys().filter(|key| !now.contains_key(*key));
    entries.extend(gone.map(|key| Entry::End { t, id: key.clone() }));
    entries
}

/// Writes down that recording stopped at `t`.
fn stop(app: &mut App, t: i64) {
    if !app.day_play.recording {
        return;
    }
    app.day_play.recording = false;
    app.day_play.known.clear();
    if let Some(date) = day_record::local_date(t) {
        write(app, date, vec![Entry::Close { t }]);
    }
}

/// Tidies on a new date, says what the writer could not do and closes off time nobody watched. True on a new date.
fn look_round(app: &mut App, now: i64, today: NaiveDate) -> bool {
    let new_day = app.day_play.date != Some(today);
    if new_day {
        app.day_play.date = Some(today);
        if let Some(writer) = writer(app) {
            writer.prune(today);
        }
    }
    if let Some(error) = app.day_play.writer.as_ref().and_then(Writer::failure) {
        app.status = format!("Could not keep the day record: {error}");
    }
    let slept = app
        .day_play
        .seen_at
        .filter(|seen| (now - seen).abs() > UNSEEN_MS);
    if let Some(seen) = slept {
        stop(app, seen);
    }
    app.day_play.seen_at = Some(now);
    new_day
}

/// Looks at the sessions and writes what changed since the last look.
fn observe(app: &mut App) {
    let now = now_millis();
    let Some(today) = day_record::local_date(now) else {
        return;
    };
    if folder(app).is_none() {
        return;
    }
    let new_day = look_round(app, now, today);
    if !app.settings.record_day {
        stop(app, now);
        return;
    }
    if super::news::settling(app) {
        return;
    }
    let mut entries = Vec::new();
    let first = !app.day_play.recording;
    if first {
        app.day_play.recording = true;
        entries.push(Entry::Open { t: now });
    }
    let open = now_open(app);
    entries.extend(changes(&app.day_play.known, &open, first || new_day, now));
    app.day_play.known = open;
    write(app, today, entries);
}

/// A pull request was merged.
pub(super) fn merged(app: &mut App, number: u64, title: &str) {
    if !app.day_play.recording {
        return;
    }
    let t = now_millis();
    if let Some(date) = day_record::local_date(t) {
        let entry = Entry::Merge {
            t,
            number,
            title: title.to_string(),
        };
        write(app, date, vec![entry]);
    }
}

/// The app is about to leave: say so, and wait for the disk.
pub(super) fn close(app: &mut App) {
    stop(app, now_millis());
    if let Some(writer) = &app.day_play.writer {
        writer.flush();
    }
}

fn load(folder: &Path, date: NaiveDate, recording: bool) -> Loaded {
    let failed = |error: std::io::Error| format!("Could not read the day record: {error}");
    let now = now_millis();
    let today = day_record::local_date(now);
    let mut days: Vec<NaiveDate> = day_record::days(folder)
        .map_err(failed)?
        .into_iter()
        .map(|(day, _)| day)
        .collect();
    days.reverse();
    let entries = day_record::read_around(folder, date).map_err(failed)?;
    let (start, end) = day_record::bounds(date).ok_or("That day cannot be shown.")?;
    // What is still open runs on only when the lines reach today's.
    let live = (recording && date.succ_opt() >= today).then_some(now);
    Ok((days, replay(&entries, start, end, live)))
}

fn read(app: &mut App) -> Task<Msg> {
    let (Some(folder), Some(date)) = (folder(app), app.day_play.shown) else {
        return Task::none();
    };
    app.day_play.request += 1;
    app.day_play.loading = true;
    app.day_play.read_at = now_millis();
    let request = app.day_play.request;
    let recording = app.day_play.recording;
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || load(&folder, date, recording))
                .await
                .unwrap_or_else(|_| Err("Reading the day record stopped.".to_string()))
        },
        move |loaded| Msg::Day(DayMsg::Loaded(request, loaded)),
    )
}

pub(super) fn tick(app: &mut App) -> Task<Msg> {
    observe(app);
    let state = &app.day_play;
    let now = now_millis();
    let running = state
        .shown
        .is_some_and(|date| date.succ_opt() >= day_record::local_date(now));
    if state.open && running && !state.loading && now - state.read_at >= AGAIN_MS {
        read(app)
    } else {
        Task::none()
    }
}

/// Shows a day from its start.
fn show(app: &mut App, date: Option<NaiveDate>) -> Task<Msg> {
    let state = &mut app.day_play;
    (state.shown, state.day, state.error) = (date, None, None);
    state.playing = false;
    read(app)
}

fn loaded(app: &mut App, result: Loaded) {
    let plays = !app.reduced_motion;
    let state = &mut app.day_play;
    state.loading = false;
    match result {
        Ok((days, day)) => {
            if state.day.is_none() {
                state.at = day.from;
                state.playing = plays && !day.lanes.is_empty();
                state.frame = None;
            }
            state.at = state.at.clamp(day.from, day.to.max(day.from));
            state.days = days;
            state.day = Some(day);
            state.error = None;
        }
        Err(error) => state.error = Some(error),
    }
}

/// Moves the playhead on by the time since the last picture.
fn step(state: &mut DayState, now: Instant) {
    let Some(day) = &state.day else {
        return;
    };
    if !state.playing {
        return;
    }
    let passed = state.frame.map_or(0.0, |last| {
        now.saturating_duration_since(last).as_secs_f64()
    });
    state.frame = Some(now);
    let span = (day.to - day.from) as f64;
    state.at += (passed.min(STEP_MOST) / PLAYS_FOR * span) as i64;
    if state.at >= day.to {
        state.at = day.to;
        state.playing = false;
    }
}

fn delete(app: &mut App) -> Task<Msg> {
    app.day_play.ask_delete = false;
    let cleared = match writer(app) {
        Some(writer) => writer.clear(),
        None => Ok(()),
    };
    app.status = match cleared {
        Ok(()) => "The day record was deleted.".to_string(),
        Err(error) => format!("Could not delete the day record: {error}"),
    };
    // What stands now is written anew, if recording is on.
    app.day_play.recording = false;
    app.day_play.known.clear();
    app.day_play.days.clear();
    app.day_play.day = None;
    Task::none()
}

pub(super) fn update(app: &mut App, message: DayMsg) -> Task<Msg> {
    match message {
        DayMsg::Open => {
            app.day_play.open = true;
            return show(app, day_record::local_date(now_millis()));
        }
        DayMsg::Close => {
            app.day_play.open = false;
            app.day_play.playing = false;
            app.day_play.day = None;
        }
        DayMsg::Pick(date) => return show(app, Some(date)),
        DayMsg::Loaded(request, result) => {
            if request == app.day_play.request && app.day_play.open {
                loaded(app, result);
            }
        }
        DayMsg::Toggle => {
            let state = &mut app.day_play;
            if let Some(day) = &state.day {
                if !state.playing && state.at >= day.to {
                    state.at = day.from;
                }
                state.playing = !state.playing;
                state.frame = None;
            }
        }
        DayMsg::Seek(seconds) => {
            let state = &mut app.day_play;
            if let Some(day) = &state.day {
                state.at = day.from + (seconds * 1000.0) as i64;
                state.playing = false;
            }
        }
        DayMsg::Frame(now) => step(&mut app.day_play, now),
        DayMsg::Record(on) => {
            change_settings(app, |settings| settings.record_day = on);
            observe(app);
        }
        DayMsg::AskDelete => app.day_play.ask_delete = true,
        DayMsg::Keep => app.day_play.ask_delete = false,
        DayMsg::Delete => return delete(app),
        DayMsg::Scene => {}
    }
    Task::none()
}
