//! The short movements the companion makes of its own accord, and when the next one is due. Every gesture ends by
//! itself. Pure, so it is tested without a window; `ui::pip` draws the pose.

use crate::companion_prefs::Who;
use chrono::NaiveDate;
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

/// The hours the companion is sleepy: from this one in the evening to this one in the morning.
const LATE_FROM: u32 = 22;
const LATE_TO: u32 = 6;
const MORNING_TO: u32 = 11;
/// How far the eyelids hang late in the evening.
pub const SLEEPY_LIDS: f32 = 0.38;
/// The seconds between two gestures of a resting companion: at least, and up to this much more.
const IDLE_GAP: (u64, u64) = (40, 50);
/// The same while agents work.
const BUSY_GAP: (u64, u64) = (180, 150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Blink,
    SlowBlink,
    LookAround,
    Stretch,
    Yawn,
    /// Pip goes after its tail.
    Chase,
    Wag,
    /// Mishmish flicks its tail.
    Flick,
    /// Mishmish kneads before a nap.
    Knead,
    /// A ball or a ball of yarn.
    Play,
    /// A hand held up and waved.
    Wave,
    /// The entrance after a switch.
    Arrive,
}

impl Gesture {
    pub fn length(self) -> Duration {
        Duration::from_millis(match self {
            Self::Blink => 600,
            Self::SlowBlink => 1900,
            Self::LookAround => 2400,
            Self::Stretch => 1900,
            Self::Yawn => 2100,
            Self::Chase => 1500,
            Self::Wag => 1300,
            Self::Flick => 1400,
            Self::Knead => 2600,
            Self::Play => 2800,
            Self::Wave => 1600,
            Self::Arrive => 700,
        })
    }
}

/// How the picture differs from the resting one. The default changes nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// How far the eyes are turned, in art units.
    pub look: (f32, f32),
    /// How far the eyelids are down, 0 open and 1 closed.
    pub lids: f32,
    /// How far the head is moved.
    pub nod: (f32, f32),
    /// The whole body's width and height, about the ground.
    pub squash: (f32, f32),
    pub lift: f32,
    /// How far the mouth is open in a yawn.
    pub yawn: f32,
    /// How far the tail is turned, in radians.
    pub tail: f32,
    /// How far each front paw is raised.
    pub paws: (f32, f32),
    /// Where the toy is, and how far it has turned.
    pub toy: Option<(f32, f32, f32)>,
    /// How far one arm is raised to wave.
    pub wave: f32,
    /// Sits up although the mood is asleep.
    pub awake: bool,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            look: (0.0, 0.0),
            lids: 0.0,
            nod: (0.0, 0.0),
            squash: (1.0, 1.0),
            lift: 0.0,
            yawn: 0.0,
            tail: 0.0,
            paws: (0.0, 0.0),
            toy: None,
            wave: 0.0,
            awake: false,
        }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rises to 1, stays there between `rise` and `fall`, and goes back to 0.
fn hold(t: f32, rise: f32, fall: f32) -> f32 {
    if t < rise {
        smooth(t / rise)
    } else if t > fall {
        smooth((1.0 - t) / (1.0 - fall))
    } else {
        1.0
    }
}

/// The pose `t` (0 to 1) of the way through `gesture`.
pub fn pose(gesture: Gesture, t: f32, who: Who) -> Pose {
    let mut pose = Pose::default();
    let t = t.clamp(0.0, 1.0);
    match gesture {
        Gesture::Blink => pose.lids = (t * TAU).sin().abs(),
        Gesture::SlowBlink => pose.lids = hold(t, 0.35, 0.65),
        Gesture::LookAround => {
            let side = if t < 0.5 {
                -hold(t * 2.0, 0.25, 0.75)
            } else {
                hold((t - 0.5) * 2.0, 0.25, 0.75)
            };
            pose.look = (side * 4.5, -0.5);
            pose.nod = (side * 2.0, 0.0);
        }
        Gesture::Stretch => {
            let deep = if who == Who::Mishmish { 1.3 } else { 1.0 };
            let down = if t < 0.55 { (t / 0.55 * PI).sin() } else { 0.0 };
            let up = if t >= 0.55 {
                ((t - 0.55) / 0.45 * PI).sin()
            } else {
                0.0
            };
            pose.squash = (
                1.0 + 0.06 * down - 0.03 * up,
                1.0 - 0.12 * down * deep + 0.05 * up,
            );
            pose.nod = (0.0, 3.0 * down - 2.0 * up);
            pose.lids = down;
        }
        Gesture::Yawn => {
            let open = hold(t, 0.4, 0.7);
            pose.yawn = open;
            pose.lids = open;
            pose.nod = (0.0, -2.5 * open);
        }
        Gesture::Chase => {
            // Two turns on the spot: the width passes through nothing and comes back mirrored.
            let turn = (smooth(t) * 2.0 * TAU).cos();
            pose.squash = (turn.abs().max(0.14).copysign(turn), 1.0);
            pose.lift = (smooth(t) * 4.0 * PI).sin().abs() * 5.0;
            pose.look = (4.0, 2.0);
        }
        // Up and out from behind the head, so the whole tail is seen going.
        Gesture::Wag => {
            pose.tail = 0.55 * hold(t, 0.15, 0.85) * (0.6 + 0.4 * (t * 4.0 * TAU).sin())
        }
        Gesture::Flick => {
            // Down and back only: upward the tail would pass behind the whiskers.
            pose.tail = (t * 2.0 * TAU).sin().abs() * 0.24 * (1.0 - t * 0.5);
            pose.look = (3.5 * hold(t, 0.2, 0.8), 1.0);
        }
        Gesture::Knead => {
            let paw = (t * 4.0 * TAU).sin() * 8.0 * hold(t, 0.1, 0.9);
            pose.paws = (paw.max(0.0), (-paw).max(0.0));
            pose.lids = hold(t, 0.15, 0.95);
            pose.nod = (paw * 0.2, 1.0);
            pose.tail = (t * TAU).sin().abs() * 0.1;
            pose.awake = true;
        }
        Gesture::Play => play(&mut pose, t),
        Gesture::Wave => {
            pose.wave = hold(t, 0.2, 0.8);
            // The tail's angle serves as the swing of the hand.
            pose.tail = (t * 3.0 * TAU).sin() * 0.22;
        }
        Gesture::Arrive => {
            // Grows from small, a little past its size, and settles.
            let back = t - 1.0;
            let size = 1.0 + 2.2 * back * back * back + 1.2 * back * back;
            let size = 0.35 + 0.65 * size;
            pose.squash = (size, size);
        }
    }
    pose
}

/// The toy rolls in from the left, is batted up twice and rolls off to the right.
fn play(pose: &mut Pose, t: f32) {
    const FLOOR: f32 = 111.0;
    let (x, y) = if t < 0.25 {
        (-16.0 + 30.0 * smooth(t / 0.25), FLOOR)
    } else if t < 0.75 {
        let part = (t - 0.25) / 0.5;
        let high = if part < 0.6 { 32.0 } else { 16.0 };
        let arc = if part < 0.6 {
            (part / 0.6 * PI).sin()
        } else {
            ((part - 0.6) / 0.4 * PI).sin()
        };
        (14.0 + 14.0 * part, FLOOR - high * arc)
    } else {
        (28.0 + 116.0 * smooth((t - 0.75) / 0.25), FLOOR)
    };
    pose.toy = Some((x, y, x / 11.0));
    let reach = |from: f32| ((x - from) / 14.0).clamp(-1.0, 1.0);
    pose.look = (reach(64.0) * 4.0, ((y - 80.0) / 8.0).clamp(-4.0, 3.0));
    pose.paws.0 = 7.0 * (1.0 - ((t - 0.27) / 0.09).abs()).max(0.0)
        + 7.0 * (1.0 - ((t - 0.56) / 0.09).abs()).max(0.0);
    if t > 0.75 {
        pose.tail = ((t - 0.75) * 12.0 * TAU).sin().abs() * 0.22;
        pose.lift = ((t - 0.75) / 0.25 * PI).sin() * 7.0;
    }
}

pub fn late(hour: u32) -> bool {
    !(LATE_TO..LATE_FROM).contains(&hour)
}

/// The companion's gestures between ticks.
#[derive(Debug, Default)]
pub struct Play {
    running: Option<(Gesture, Instant)>,
    next: Option<Instant>,
    seed: u32,
    /// Whether it was asleep at the last tick.
    pub asleep: bool,
    /// The day it has had its morning stretch.
    stretched: Option<NaiveDate>,
    /// When it last cheered a passing test run.
    pub tests_cheered: Option<Instant>,
}

impl Play {
    pub fn start(&mut self, gesture: Gesture, now: Instant) {
        self.running = Some((gesture, now));
    }

    pub fn stop(&mut self) {
        self.running = None;
    }

    /// The gesture running at `now` and how far it is, 0 to 1.
    pub fn at(&self, now: Instant) -> Option<(Gesture, f32)> {
        let (gesture, since) = self.running?;
        let passed = now.saturating_duration_since(since);
        (passed < gesture.length()).then(|| {
            (
                gesture,
                passed.as_secs_f32() / gesture.length().as_secs_f32(),
            )
        })
    }

    /// The gesture that was started last and when.
    pub fn current(&self) -> Option<(Gesture, Instant)> {
        self.running
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Drops a gesture that has ended.
    pub fn expire(&mut self, now: Instant) {
        if self.at(now).is_none() {
            self.running = None;
        }
    }

    fn roll(&mut self) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        u64::from(self.seed >> 16)
    }

    /// Starts a gesture when one is due: rarer and quieter while agents work, sleepy ones late in the evening and
    /// a stretch first thing in the morning.
    pub fn idle(&mut self, who: Who, busy: bool, hour: u32, day: NaiveDate, now: Instant) {
        let (least, more) = if busy { BUSY_GAP } else { IDLE_GAP };
        let wait = Duration::from_secs(least + self.roll() % more);
        let Some(due) = self.next else {
            self.next = Some(now + wait);
            return;
        };
        if self.running.is_some() || now < due {
            return;
        }
        let morning = (LATE_TO..MORNING_TO).contains(&hour) && self.stretched != Some(day);
        let choices: &[Gesture] = match (who, busy, late(hour)) {
            (Who::Pip, true, _) => &[Gesture::Blink, Gesture::LookAround],
            (Who::Mishmish, true, _) => &[Gesture::SlowBlink, Gesture::LookAround],
            (Who::Pip, false, true) => &[Gesture::Yawn, Gesture::Blink, Gesture::Yawn],
            (Who::Mishmish, false, true) => &[Gesture::Yawn, Gesture::SlowBlink, Gesture::Yawn],
            (Who::Pip, false, false) => &[
                Gesture::LookAround,
                Gesture::Wag,
                Gesture::Chase,
                Gesture::Stretch,
                Gesture::Blink,
                Gesture::Yawn,
            ],
            (Who::Mishmish, false, false) => &[
                Gesture::SlowBlink,
                Gesture::Flick,
                Gesture::LookAround,
                Gesture::Stretch,
                Gesture::SlowBlink,
                Gesture::Yawn,
            ],
            (_, true, _) => &[Gesture::Blink, Gesture::LookAround],
            (_, false, true) => &[Gesture::Yawn, Gesture::Blink, Gesture::Yawn],
            (_, false, false) => &[
                Gesture::LookAround,
                Gesture::Wave,
                Gesture::Blink,
                Gesture::Stretch,
                Gesture::Blink,
                Gesture::Yawn,
            ],
        };
        let gesture = if morning && !busy {
            self.stretched = Some(day);
            Gesture::Stretch
        } else {
            // The low bits of this generator repeat too soon to pick with.
            let pick = (self.roll() >> 4) as usize % choices.len();
            choices[pick]
        };
        self.running = Some((gesture, now));
        self.next = Some(now + gesture.length() + wait);
    }

    /// Puts the next idle gesture off, as after a wake or a time when nothing may move.
    pub fn rest(&mut self) {
        self.next = None;
    }
}
