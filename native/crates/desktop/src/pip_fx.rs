//! The hearts and confetti that float above Pip for a moment, with the released app's counts, reach and times.

use std::time::{Duration, Instant};

const MAX: usize = 40;
const CONFETTI: usize = 28;
/// How long one heart or one piece of confetti is in the air.
pub const HEART_LIFE: Duration = Duration::from_millis(1100);
pub const CONFETTI_LIFE: Duration = Duration::from_millis(1300);
const HEART_EVERY: Duration = Duration::from_millis(110);

/// One thing in the air. Offsets are in pixels; `x` and `y` are shares of Pip's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub heart: bool,
    pub color: usize,
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    /// Degrees turned by the end.
    pub turn: f32,
    pub born: Instant,
}

impl Particle {
    pub fn life(&self) -> Duration {
        if self.heart {
            HEART_LIFE
        } else {
            CONFETTI_LIFE
        }
    }
}

#[derive(Debug, Default)]
pub struct Effects {
    pub particles: Vec<Particle>,
    seed: u32,
}

impl Effects {
    fn between(&mut self, low: f32, high: f32) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        low + (high - low) * f32::from((self.seed >> 16) as u16) / f32::from(u16::MAX)
    }

    fn add(&mut self, particle: Particle) {
        if self.particles.len() < MAX {
            self.particles.push(particle);
        }
    }

    pub fn hearts(&mut self, count: u32, now: Instant) {
        for i in 0..count {
            let particle = Particle {
                heart: true,
                color: 0,
                x: 0.5 + self.between(-0.3, 0.3),
                y: 0.2,
                dx: self.between(-24.0, 24.0),
                dy: -64.0,
                turn: 0.0,
                born: now + HEART_EVERY * i,
            };
            self.add(particle);
        }
    }

    pub fn confetti(&mut self, now: Instant) {
        for i in 0..CONFETTI {
            let particle = Particle {
                heart: false,
                color: i % 5,
                x: 0.5,
                y: 0.3,
                dx: self.between(-130.0, 130.0),
                dy: self.between(-150.0, 50.0),
                turn: self.between(-360.0, 360.0),
                born: now,
            };
            self.add(particle);
        }
    }

    /// Drops what has landed.
    pub fn expire(&mut self, now: Instant) {
        self.particles
            .retain(|p| now.saturating_duration_since(p.born) < p.life());
    }
}
