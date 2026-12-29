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
    /// Set down after a drag or a throw.
    Land,
    /// Two jumps with both arms up: a list is finished or a change is merged.
    Party,
    /// Shakes its head over a failed test run.
    Worry,
    Dance,
    /// Nods along to a tune.
    Groove,
    /// Shakes itself from head to foot.
    Shake,
    /// Mar3y on his back for a belly rub.
    Belly,
    /// Mar3y pushes a cup off its table.
    Cup,
    /// Mar3y sits in a box.
    Boxed,
    /// Mar3y eats a ful sandwich.
    Ful,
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
            Self::Land => 480,
            Self::Party => 1700,
            Self::Worry => 2000,
            Self::Dance => 2600,
            Self::Groove => 2400,
            Self::Shake => 900,
            Self::Belly => 3000,
            Self::Cup => 4200,
            Self::Boxed => 5000,
            Self::Ful => 5600,
        })
    }
}

/// The eyes of a scene between two companions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gaze {
    #[default]
    Open,
    Wide,
    Happy,
    Shut,
    Cross,
    Dizzy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lips {
    #[default]
    Smile,
    Flat,
    Frown,
    Shout,
    Wavy,
}

/// The face of a companion in a scene with another one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mien {
    pub gaze: Gaze,
    pub lips: Lips,
    /// How far the dizzy eyes have turned, in radians.
    pub spin: f32,
    pub blush: f32,
    /// The size of the flower on its head, 0 for none.
    pub flower: f32,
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
    /// How far the whole body leans, in radians, about the point it is held by.
    pub lean: f32,
    /// What Mar3y was given and how far he is with it.
    pub treat: Option<(Gesture, f32)>,
    /// Its face while it plays a scene with the other companion.
    pub mien: Option<Mien>,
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
            lean: 0.0,
            treat: None,
            mien: None,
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
        Gesture::Play => {
            pose.awake = true;
            match who {
                Who::Pip | Who::Mishmish | Who::Fen | Who::Claude | Who::Codex => {
                    play(&mut pose, t)
                }
                Who::Dot | Who::Nilo | Who::Pim | Who::Antigravity => juggle(&mut pose, t),
                Who::Mar3y => pose.treat = Some((gesture, t)),
            }
        }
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
        Gesture::Land => {
            // Flat at once, then up past its height, smaller each time.
            let bounce = (t * 1.5 * TAU).sin() * (1.0 - t).powi(2);
            pose.squash = (1.0 + 0.16 * bounce, 1.0 - 0.2 * bounce);
            pose.lids = (bounce * 0.6).max(0.0);
        }
        Gesture::Party => {
            let jump = (t * TAU).sin().abs();
            pose.lift = jump * 15.0;
            pose.squash = (1.05 - 0.08 * jump, 0.94 + 0.1 * jump);
            pose.paws = (9.0 * jump, 9.0 * jump);
            pose.wave = hold(t, 0.1, 0.9);
            pose.tail = (t * 5.0 * TAU).sin() * 0.3;
            pose.look = (0.0, -3.0);
            pose.awake = true;
        }
        Gesture::Worry => {
            let held = hold(t, 0.15, 0.85);
            pose.nod = ((t * 3.0 * TAU).sin() * 3.0 * held, 2.0 * held);
            pose.squash = (1.0 + 0.02 * held, 1.0 - 0.04 * held);
            pose.lids = 0.32 * held;
            pose.look = (0.0, 3.0 * held);
        }
        Gesture::Dance => {
            let held = hold(t, 0.1, 0.9);
            let beat = (t * 4.0 * TAU).sin() * held;
            pose.lean = beat * 0.09;
            pose.lift = beat.abs() * 4.0;
            pose.paws = (beat.max(0.0) * 7.0, (-beat).max(0.0) * 7.0);
            pose.tail = beat * 0.25;
            pose.look = (beat * 3.0, 0.0);
        }
        Gesture::Groove => {
            let beat = (t * 5.0 * TAU).sin().abs() * hold(t, 0.1, 0.9);
            pose.nod = (0.0, beat * 3.5);
            pose.lids = 0.7 * hold(t, 0.15, 0.9);
        }
        Gesture::Shake => {
            let fast = (t * 7.0 * TAU).sin() * hold(t, 0.1, 0.6);
            pose.lean = fast * 0.07;
            pose.nod = (fast * -2.5, 0.0);
            pose.lids = hold(t, 0.1, 0.8);
        }
        Gesture::Belly | Gesture::Cup | Gesture::Boxed | Gesture::Ful => {
            pose.treat = Some((gesture, t));
            pose.awake = true;
        }
    }
    pose
}

/// The swing of a companion that hangs from the pointer: it trails the way it is carried and swings to rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct Swing {
    pub angle: f32,
    speed: f32,
    last: Option<(f32, Instant)>,
}

impl Swing {
    const MOST: f32 = 0.32;
    /// How far it trails for each pixel a second.
    const TRAIL: f32 = 0.0005;
    const PULL: f32 = 130.0;
    const DRAG: f32 = 9.0;

    /// The swing at `now`, with the companion held at `x`, or let go.
    #[must_use]
    pub fn at(self, x: Option<f32>, now: Instant) -> Self {
        let Some((from, then)) = self.last else {
            return Self {
                last: Some((x.unwrap_or_default(), now)),
                ..self
            };
        };
        let passed = now.saturating_duration_since(then).as_secs_f32();
        if passed <= 0.0 {
            return self;
        }
        // A long gap between two pictures must not throw the spring.
        let step = passed.min(0.033);
        let carried = x.map_or(0.0, |x| (x - from) / passed);
        let rest = (-carried * Self::TRAIL).clamp(-Self::MOST, Self::MOST);
        let speed =
            self.speed + ((rest - self.angle) * Self::PULL - self.speed * Self::DRAG) * step;
        let angle = (self.angle + speed * step).clamp(-Self::MOST, Self::MOST);
        Self {
            angle,
            speed,
            last: Some((x.unwrap_or(from), now)),
        }
    }

    /// Whether it hangs straight and still.
    pub fn rests(&self) -> bool {
        self.angle.abs() < 0.006 && self.speed.abs() < 0.05
    }
}

/// The toy is thrown in, goes over the head from hand to hand and back, and is tossed away with a jump.
fn juggle(pose: &mut Pose, t: f32) {
    const HANDS: (f32, f32) = (24.0, 104.0);
    const LOW: f32 = 98.0;
    // Where a throw starts and ends, how high it goes, and its part of the time.
    const THROWS: [(f32, f32, f32, f32, f32); 4] = [
        (-16.0, HANDS.0, 50.0, 0.0, 0.18),
        (HANDS.0, HANDS.1, 86.0, 0.22, 0.48),
        (HANDS.1, HANDS.0, 86.0, 0.52, 0.76),
        (HANDS.0, 148.0, 92.0, 0.8, 1.0),
    ];
    let (mut x, mut y) = (-30.0, LOW);
    for (from, to, high, start, end) in THROWS {
        if t >= start {
            let part = ((t - start) / (end - start)).min(1.0);
            x = from + (to - from) * part;
            y = LOW - high * (part * PI).sin();
        }
    }
    pose.toy = Some((x, y, t * 2.0 * TAU));
    let side = ((x - 64.0) / 40.0).clamp(-1.0, 1.0);
    pose.look = (side * 4.0, ((y - 60.0) / 10.0).clamp(-4.0, 3.0));
    // Each hand goes up as it throws and dips as it catches.
    let near = |at: f32| (1.0 - ((t - at) / 0.08).abs()).max(0.0);
    pose.paws = (
        13.0 * smooth(near(0.24).max(near(0.82))),
        13.0 * smooth(near(0.54)),
    );
    let caught = smooth(near(0.19).max(near(0.49)).max(near(0.77)));
    pose.squash = (1.0 + 0.05 * caught, 1.0 - 0.06 * caught);
    pose.lean = side * 0.07 * hold(t, 0.15, 0.85);
    pose.lift = if t > 0.8 {
        ((t - 0.8) / 0.2 * PI).sin() * 14.0
    } else {
        0.0
    };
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
    // A little jump with each bat.
    let bat = |at: f32| (1.0 - ((t - at) / 0.1).abs()).max(0.0);
    pose.lift = 6.0 * smooth(bat(0.32)).max(smooth(bat(0.62)));
    pose.lean = 0.05 * (t * 3.0 * TAU).sin() * hold(t, 0.15, 0.85);
    pose.paws.0 = 7.0 * (1.0 - ((t - 0.27) / 0.09).abs()).max(0.0)
        + 7.0 * (1.0 - ((t - 0.56) / 0.09).abs()).max(0.0);
    if t > 0.75 {
        pose.tail = ((t - 0.75) * 12.0 * TAU).sin().abs() * 0.22;
        pose.lift = ((t - 0.75) / 0.25 * PI).sin() * 7.0;
    }
}

/// Whether a command typed in a terminal runs tests, such as `cargo test` or `cd app && npm run test:unit`.
pub fn is_test_run(command: &str) -> bool {
    const RUNNERS: [&str; 5] = ["pytest", "vitest", "jest", "ctest", "phpunit"];
    const TOOLS: [&str; 13] = [
        "cargo",
        "dotnet",
        "npm",
        "pnpm",
        "yarn",
        "bun",
        "go",
        "ng",
        "deno",
        "flutter",
        "mvn",
        "gradle",
        "playwright",
    ];
    command.split(['&', '|', ';']).any(|part| {
        let words: Vec<&str> = part.split_whitespace().take(5).collect();
        let first = |names: &[&str]| words.iter().position(|word| names.contains(word));
        first(&RUNNERS).is_some_and(|at| at <= 2)
            || first(&TOOLS).is_some_and(|at| {
                at <= 1
                    && words[at + 1..]
                        .iter()
                        .any(|word| *word == "test" || word.starts_with("test:"))
            })
    })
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
            (Who::Mishmish | Who::Mar3y, true, _) => &[Gesture::SlowBlink, Gesture::LookAround],
            (Who::Pip, false, true) => &[Gesture::Yawn, Gesture::Blink, Gesture::Yawn],
            (Who::Mishmish | Who::Mar3y, false, true) => {
                &[Gesture::Yawn, Gesture::SlowBlink, Gesture::Yawn]
            }
            (Who::Pip, false, false) => &[
                Gesture::LookAround,
                Gesture::Wag,
                Gesture::Chase,
                Gesture::Stretch,
                Gesture::Shake,
                Gesture::Dance,
                Gesture::Blink,
                Gesture::Yawn,
            ],
            (Who::Mishmish, false, false) => &[
                Gesture::SlowBlink,
                Gesture::Flick,
                Gesture::LookAround,
                Gesture::Stretch,
                Gesture::Shake,
                Gesture::Groove,
                Gesture::SlowBlink,
                Gesture::Yawn,
            ],
            (Who::Mar3y, false, false) => &[
                Gesture::SlowBlink,
                Gesture::Flick,
                Gesture::LookAround,
                Gesture::Stretch,
                Gesture::Cup,
                Gesture::Groove,
                Gesture::Boxed,
                Gesture::Yawn,
            ],
            (_, true, _) => &[Gesture::Blink, Gesture::LookAround],
            (_, false, true) => &[Gesture::Yawn, Gesture::Blink, Gesture::Yawn],
            (_, false, false) => &[
                Gesture::LookAround,
                Gesture::Wave,
                Gesture::Dance,
                Gesture::Blink,
                Gesture::Stretch,
                Gesture::Groove,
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
