//! Pip, the companion: the mood the sessions give, and the small motion it makes (breathing and a
//! hop when a session starts waiting for the user). Pure, so it is tested without a window; the
//! drawing is in `view::companion`.

use std::time::{Duration, Instant};

/// The fastest the companion animates: the frame rate of Dawsha 1's frame loop.
pub const FRAME_INTERVAL: Duration = Duration::from_micros(16_667);
/// The longest step one frame may take, so a stall never jumps the animation (as Dawsha 1 clamps it).
pub const MAX_STEP_SECS: f32 = 0.033;
/// Nothing has run for this long: Pip curls up.
pub const SLEEP_AFTER: Duration = Duration::from_secs(4 * 60);
/// How long one breath takes, in seconds.
const BREATH_SECS: f32 = 3.0;
/// How far the breath lifts the body, in art units (the art is 128 units square).
const BREATH_HEIGHT: f32 = 1.5;
/// The upward speed a hop starts with, in art units per second.
const HOP_SPEED: f32 = 200.0;
const GRAVITY: f32 = 900.0;

/// The mood Pip wears, as Dawsha 1's companion shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Idle,
    Working,
    Waiting,
    Sleeping,
}

/// Pip's state between frames.
#[derive(Debug, Clone)]
pub struct Companion {
    /// Sessions that need the user, and sessions that are working, at the last observation.
    pub needs: usize,
    pub working: usize,
    /// Whether Pip was asleep at the last tick, so one nap is counted once.
    pub asleep: bool,
    last_active: Instant,
    last_frame: Option<Instant>,
    clock: f32,
    lift: f32,
    lift_speed: f32,
    hops: u32,
    hopped_at: Option<Instant>,
}

impl Companion {
    /// Pip at rest, awake, as the window starts.
    pub fn new(now: Instant) -> Self {
        Self {
            needs: 0,
            working: 0,
            asleep: false,
            last_active: now,
            last_frame: None,
            clock: 0.0,
            lift: 0.0,
            lift_speed: 0.0,
            hops: 0,
            hopped_at: None,
        }
    }

    /// Takes the sessions' counts. Pip hops when the number waiting for the user goes up, and any
    /// session that works or waits keeps it awake. Returns true when it hopped.
    pub fn observe(&mut self, needs: usize, working: usize, now: Instant) -> bool {
        let rose = needs > self.needs;
        self.needs = needs;
        self.working = working;
        if needs > 0 || working > 0 {
            self.last_active = now;
        }
        if rose {
            self.hop();
        }
        rose
    }

    /// The mood at `now`, as Dawsha 1's companion derives it from the sessions.
    pub fn mood(&self, now: Instant) -> Mood {
        if self.needs > 0 {
            Mood::Waiting
        } else if self.working > 0 {
            Mood::Working
        } else if now.saturating_duration_since(self.last_active) >= SLEEP_AFTER {
            Mood::Sleeping
        } else {
            Mood::Idle
        }
    }

    /// Moves the animation on by one frame. Nothing moves when `animate` is false (reduced motion),
    /// and no frame is taken sooner than [`FRAME_INTERVAL`] after the last. Returns true when the
    /// picture changed.
    pub fn advance(&mut self, now: Instant, animate: bool) -> bool {
        if !animate {
            self.last_frame = None;
            return false;
        }
        let Some(last) = self.last_frame else {
            self.last_frame = Some(now);
            return false;
        };
        let elapsed = now.saturating_duration_since(last);
        // A display's frame arrives a hair early as often as late.
        if elapsed + Duration::from_millis(2) < FRAME_INTERVAL {
            return false;
        }
        self.last_frame = Some(now);
        let dt = elapsed.as_secs_f32().min(MAX_STEP_SECS);
        self.clock += dt;
        if self.lift > 0.0 || self.lift_speed > 0.0 {
            self.lift_speed -= GRAVITY * dt;
            self.lift += self.lift_speed * dt;
            if self.lift <= 0.0 {
                self.lift = 0.0;
                self.lift_speed = 0.0;
            }
        }
        true
    }

    /// A hop of joy.
    pub fn hop(&mut self) {
        self.lift_speed = HOP_SPEED;
        self.hops = self.hops.wrapping_add(1);
        self.hopped_at = Some(Instant::now());
    }

    /// How many hops there have been, so a widget can tell a new one.
    pub fn hops(&self) -> u32 {
        self.hops
    }

    pub fn hopped_at(&self) -> Option<Instant> {
        self.hopped_at
    }

    /// Whether anything moves in this mood: a resting or sleeping Pip is still, so it costs no redraws.
    pub fn moving(&self, mood: Mood) -> bool {
        matches!(mood, Mood::Working | Mood::Waiting) || self.lift > 0.0 || self.lift_speed > 0.0
    }

    /// How far the body is raised by the breath, in art units.
    pub fn breath(&self) -> f32 {
        let phase = self.clock * std::f32::consts::TAU / BREATH_SECS;
        phase.sin() * BREATH_HEIGHT
    }

    /// A slow swing from -1 to 1 that moves only while the companion does.
    pub fn sway(&self) -> f32 {
        (self.clock * std::f32::consts::TAU / (BREATH_SECS * 0.8)).sin()
    }

    /// How far the body is hopped up, in art units; zero on the ground.
    pub fn lift(&self) -> f32 {
        self.lift
    }
}

/// Whether Pip animates: not when Windows asks for reduced motion. Pip still shows, still.
pub fn animates(reduced_motion: bool) -> bool {
    !reduced_motion
}
