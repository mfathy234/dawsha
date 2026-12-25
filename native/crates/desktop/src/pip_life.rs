//! What Pip does beyond its moods: walking to a waiting pane, the recap after an absence, the cheer for a merge,
//! mission or handover, the nudge near a limit and its two sounds. Pure, so it is tested without a window.

use crate::companion_prefs::Who;
use crate::gesture::Play;
use crate::ui::joined;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How long away from the window before Pip has a recap.
pub const RECAP_AWAY: Duration = Duration::from_secs(10 * 60);
/// How long a recap, a nudge and a cheer stay.
pub const RECAP_FOR: Duration = Duration::from_secs(45);
pub const NUDGE_FOR: Duration = Duration::from_secs(60);
pub const CHEER_FOR: Duration = Duration::from_millis(2800);
/// How often the waiting pane is read for its question.
pub const LOOK_EVERY: Duration = Duration::from_millis(250);
/// How long one walk takes.
pub const WALK: Duration = Duration::from_millis(600);
/// A session that worked this long is cheered when it finishes.
pub const LONG_RUN: Duration = Duration::from_secs(20 * 60);
/// Passing test runs are cheered no closer together than this.
pub const TESTS_EVERY: Duration = Duration::from_secs(10 * 60);
const EVENTS_MAX: usize = 1_000;
const NUDGE_PERCENT: f64 = 80.0;
const NUDGE_RESET_PERCENT: f64 = 65.0;

/// Something worth telling or cheering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipEvent {
    /// A session finished a reply.
    Finished {
        session: u64,
        name: String,
    },
    /// A session finished after working for [`LONG_RUN`] or more.
    LongRun {
        name: String,
    },
    TestsPassed,
    /// A session finished every step of its to-do list.
    ListDone {
        name: String,
    },
    Merged {
        number: Option<u64>,
    },
    Mission {
        name: String,
    },
    Handover {
        name: String,
        to: String,
    },
}

impl PipEvent {
    /// What `who` says at once, for the events it cheers.
    pub fn cheer(&self, who: Who) -> Option<String> {
        let eager = who.eager();
        let pick = |loud: &str, soft: &str| Some(if eager { loud } else { soft }.to_string());
        match self {
            Self::Merged {
                number: Some(number),
            } => Some(if eager {
                format!("PR #{number} merged!")
            } else {
                format!("PR #{number} merged. Very tidy.")
            }),
            Self::Merged { number: None } => {
                pick("Pull request merged!", "Pull request merged. Very tidy.")
            }
            Self::Mission { .. } => pick("Mission finished!", "Mission finished. I supervised."),
            Self::Handover { .. } => pick("Handed over cleanly", "Handed over. Neatly done."),
            Self::TestsPassed => pick("Tests passed!", "Tests passed. As they should."),
            Self::ListDone { name } => Some(if eager {
                format!("{} finished its whole list!", joined(name))
            } else {
                format!("{} finished its list. All of it.", joined(name))
            }),
            Self::LongRun { name } => Some(if eager {
                format!("{} is done. That was a long one!", joined(name))
            } else {
                format!("{} is done. Patience pays.", joined(name))
            }),
            Self::Finished { .. } => None,
        }
    }
}

/// What a button on Pip's note does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipAct {
    /// Answer the permission prompt this session showed.
    Allow(u64, String),
    Open(u64),
    /// Go to the Orchestrator that asks; the question is the second part.
    OpenRun(String, String),
    /// Continue the chat with Codex, in this session.
    Switch(u64),
    Dismiss,
}

/// The kinds of note, the least pressing first; a note only replaces one that is not above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoteKind {
    Cheer,
    Nudge,
    Recap,
    Ask,
}

/// One session on a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSession {
    pub session: u64,
    pub name: String,
    pub about: String,
}

/// What Pip is saying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub kind: NoteKind,
    pub title: Option<String>,
    /// Sessions, each with a few words about it; pressing one opens it.
    pub sessions: Vec<NoteSession>,
    pub lines: Vec<String>,
    pub actions: Vec<(String, PipAct)>,
    pub until: Option<Instant>,
}

/// Pip on its way to a point, or standing there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walk {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub since: Instant,
    /// Whether it is on the way back to its own corner.
    pub home: bool,
}

impl Walk {
    /// Where Pip's top left corner is at `now`; with reduced motion it is at the end at once.
    pub fn at(&self, now: Instant, still: bool) -> (f32, f32) {
        let passed = now.saturating_duration_since(self.since).as_secs_f32();
        let t = if still {
            1.0
        } else {
            (passed / WALK.as_secs_f32()).min(1.0)
        };
        let eased = 1.0 - (1.0 - t).powi(3);
        (
            self.from.0 + (self.to.0 - self.from.0) * eased,
            self.from.1 + (self.to.1 - self.from.1) * eased,
        )
    }

    /// Whether it has not arrived yet.
    pub fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) < WALK
    }
}

/// Where Pip stands at the bottom middle of a pane, kept inside the window; none when the pane is smaller than Pip.
pub fn walk_spot(
    (x, y, width, height): (f32, f32, f32, f32),
    viewport: (f32, f32),
    size: f32,
) -> Option<(f32, f32)> {
    const PAD: f32 = 8.0;
    if width < size || height < size {
        return None;
    }
    let left = (x + (width - size) / 2.0).min(viewport.0 - PAD - size);
    let top = (y + height - 6.0 - size).min(viewport.1 - PAD - size);
    Some((left.max(PAD), top.max(PAD)))
}

/// What Pip remembers between ticks.
#[derive(Debug, Default)]
pub struct PipLife {
    pub note: Option<Note>,
    events: Vec<(Instant, PipEvent)>,
    pub working: HashSet<u64>,
    /// When each session that is working, or waiting in the middle of it, began.
    pub working_since: HashMap<u64, Instant>,
    pub play: Play,
    pub need_since: HashMap<u64, (Instant, String)>,
    /// The waiting session whose question was answered or opened from the note.
    pub answered: Option<u64>,
    /// The Orchestrator question already opened from the note.
    pub put_off: Option<(String, String)>,
    pub nudged: HashSet<u64>,
    pub away_since: Option<Instant>,
    pub walk: Option<Walk>,
    /// How far up from the window's bottom Pip keeps clear for a notice in the corner.
    pub over_notice: f32,
    /// When the waiting pane was last read.
    pub looked: Option<Instant>,
    pub fx: crate::pip_fx::Effects,
}

impl PipLife {
    pub fn log(&mut self, at: Instant, event: PipEvent) {
        if self.events.len() >= EVENTS_MAX {
            self.events.remove(0);
        }
        self.events.push((at, event));
    }

    /// Shows `note` unless a more pressing one is up. Returns whether it shows.
    pub fn say(&mut self, note: Note) -> bool {
        let free = self.note.as_ref().is_none_or(|up| up.kind <= note.kind);
        if free {
            self.note = Some(note);
        }
        free
    }

    pub fn hush(&mut self, kind: NoteKind) {
        if self.note.as_ref().is_some_and(|note| note.kind == kind) {
            self.note = None;
        }
    }

    pub fn expire(&mut self, now: Instant) {
        self.fx.expire(now);
        if self
            .note
            .as_ref()
            .and_then(|note| note.until)
            .is_some_and(|until| now >= until)
        {
            self.note = None;
        }
    }

    /// The events since `since`, the oldest first.
    pub fn events_since(&self, since: Instant) -> impl Iterator<Item = &PipEvent> {
        self.events
            .iter()
            .filter(move |(at, _)| *at >= since)
            .map(|(_, event)| event)
    }

    /// Whether a limit reading has reached the point where Pip suggests another agent; a reading that fell back
    /// arms it again.
    pub fn nudge_due(&mut self, session: u64, percent: f64) -> bool {
        if percent < NUDGE_RESET_PERCENT {
            self.nudged.remove(&session);
            return false;
        }
        percent >= NUDGE_PERCENT && !self.nudged.contains(&session)
    }
}

/// "12 min" or "2 h 5 min".
pub fn minutes_text(time: Duration) -> String {
    let total = ((time.as_secs() + 30) / 60).max(1);
    match (total / 60, total % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// Which of Pip's two sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Needs,
    Done,
}

/// The sound as a WAV file in memory, made from Dawsha 1's tones: a few short sine notes.
pub fn wav(sound: Sound) -> &'static [u8] {
    static NEEDS: OnceLock<Vec<u8>> = OnceLock::new();
    static DONE: OnceLock<Vec<u8>> = OnceLock::new();
    match sound {
        Sound::Needs => NEEDS.get_or_init(|| tones(&[660.0, 880.0], 0.09, 0.05)),
        Sound::Done => DONE.get_or_init(|| tones(&[523.0, 659.0, 784.0], 0.08, 0.04)),
    }
}

fn tones(notes: &[f32], step: f32, volume: f32) -> Vec<u8> {
    const RATE: u32 = 22_050;
    let length = step * notes.len() as f32 + 0.15;
    let samples: Vec<i16> = (0..(length * RATE as f32) as u32)
        .map(|index| {
            let time = index as f32 / RATE as f32;
            let value: f32 = notes
                .iter()
                .enumerate()
                .map(|(at, frequency)| {
                    let local = time - step * at as f32;
                    if !(0.0..step + 0.12).contains(&local) {
                        return 0.0;
                    }
                    let rise = (local / 0.015).min(1.0);
                    let fall = (-6.0 * local / (step + 0.12)).exp();
                    (local * frequency * std::f32::consts::TAU).sin() * rise * fall * volume
                })
                .sum();
            (value.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
        })
        .collect();
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    for part in [16u32, 0x0001_0001, RATE, RATE * 2, 0x0010_0002] {
        out.extend(part.to_le_bytes());
    }
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    for sample in samples {
        out.extend(sample.to_le_bytes());
    }
    out
}
