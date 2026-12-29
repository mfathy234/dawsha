//! Mar3y: white, one green eye and one blue.

use super::blocks::{Blocks, Place};
use super::building::Plan;

const COAT: u32 = 0xf8_f5f0;
const SHADE: u32 = 0xdc_d4ca;
const PINK: u32 = 0xeb_a6a0;
/// Units he walks in a second.
const PACE: f32 = 17.0;
/// How long he sits between two walks.
const SITS: f32 = 7.0;
const PURRS: f32 = 1.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mood {
    #[default]
    Sleeps,
    Sits,
    Walks,
}

#[derive(Debug, Default)]
pub struct Cat {
    pub x: f32,
    pub z: f32,
    heading: f32,
    to: (f32, f32),
    mood: Mood,
    left: f32,
    purrs: f32,
    walks: u32,
}

impl Cat {
    pub fn new(plan: &Plan) -> Self {
        let (x, z) = plan.cushion;
        Self {
            x,
            z,
            to: (x, z),
            ..Self::default()
        }
    }

    pub fn moves(&self) -> bool {
        self.mood != Mood::Sleeps || self.purrs > 0.0
    }

    pub fn pet(&mut self) {
        self.purrs = PURRS;
        if self.mood == Mood::Sleeps {
            self.mood = Mood::Sits;
            self.left = SITS;
        }
    }

    /// He strolls the corridor while somebody works, and sleeps on his cushion otherwise.
    pub fn step(&mut self, dt: f32, plan: &Plan, busy: bool) {
        self.purrs = (self.purrs - dt).max(0.0);
        match self.mood {
            Mood::Walks => {
                let (dx, dz) = (self.to.0 - self.x, self.to.1 - self.z);
                let far = dx.hypot(dz);
                if far < PACE * dt + 0.1 {
                    (self.x, self.z) = self.to;
                    let home = self.to == plan.cushion;
                    self.mood = if home && !busy {
                        Mood::Sleeps
                    } else {
                        Mood::Sits
                    };
                    self.left = SITS;
                } else {
                    self.x += dx / far * PACE * dt;
                    self.z += dz / far * PACE * dt;
                    self.heading = super::math::turn(self.heading, dx.atan2(dz), 0.16);
                }
            }
            Mood::Sits | Mood::Sleeps => {
                self.left -= dt;
                let wakes = self.mood == Mood::Sits || busy;
                if self.left <= 0.0 && wakes && self.purrs <= 0.0 {
                    self.walks += 1;
                    self.to = if busy && self.walks % 4 != 0 {
                        let part = super::blocks::chance(self.walks as f32 + 0.3);
                        (14.0 + part * (plan.width - 28.0), 66.0)
                    } else {
                        plan.cushion
                    };
                    self.mood = Mood::Walks;
                }
            }
        }
    }

    /// `bed` is how high he lies on his cushion.
    pub fn draw(&self, out: &mut Blocks, time: f32, bed: f32) {
        let at = Place::HERE.moved(self.x, 0.3, self.z);
        match self.mood {
            Mood::Walks => walking(out, &at.turned(self.heading), time),
            Mood::Sits => {
                let wag = if self.purrs > 0.0 {
                    (time * 9.0).sin() * 0.12
                } else {
                    0.0
                };
                sitting(out, &at.turned(0.25), time, wag);
            }
            Mood::Sleeps => lying(out, &at.moved(0.0, bed, 0.0).turned(0.25)),
        }
    }
}

fn head(out: &mut Blocks, at: &Place, asleep: bool) {
    out.solid(at, [-5.0, 0.0, -3.5, 10.0, 7.4, 7.0], COAT);
    out.solid(at, [-4.0, -0.8, -3.0, 8.0, 1.0, 6.0], SHADE);
    for x in [-5.0, 2.0] {
        out.solid(at, [x, 7.0, -1.0, 3.0, 2.6, 2.0], COAT);
        out.solid(at, [x + 0.7, 7.0, 0.9, 1.6, 1.6, 0.4], PINK);
    }
    out.solid(at, [-0.8, 2.0, 3.5, 1.6, 1.0, 0.5], PINK);
    out.solid(at, [-1.9, 0.5, 3.3, 3.8, 1.6, 0.4], SHADE);
    for (up, lean) in [(1.9, 0.08), (1.2, -0.08)] {
        let whiskers = at.moved(0.0, up, 3.6).leaning(lean);
        out.solid(&whiskers, [-7.0, 0.0, 0.0, 4.6, 0.12, 0.12], 0xd8_cfc6);
        let whiskers = at.moved(0.0, up, 3.6).leaning(-lean);
        out.solid(&whiskers, [2.4, 0.0, 0.0, 4.6, 0.12, 0.12], 0xd8_cfc6);
    }
    for (x, color) in [(-3.6, 0x93_a83a), (1.4, 0x4d_a3e6)] {
        if asleep {
            out.lit(at, [x, 3.4, 3.5, 2.4, 0.7, 0.3], 0x57_4b45);
        } else {
            out.lit(at, [x, 3.0, 3.5, 2.2, 2.8, 0.3], color);
            out.lit(at, [x + 0.6, 3.2, 3.8, 1.0, 2.2, 0.2], 0x1d_1a18);
            out.lit(at, [x + 0.5, 4.8, 3.95, 0.6, 0.6, 0.1], 0xff_ffff);
        }
    }
}

fn walking(out: &mut Blocks, at: &Place, time: f32) {
    let step = (time * 11.0).sin();
    out.solid(at, [-3.4, 3.0, -8.0, 6.8, 6.0, 14.0], COAT);
    head(out, &at.moved(0.0, 7.0, 8.0), false);
    let legs = [
        (-2.2, 4.0, -1.0),
        (2.2, 4.0, 1.0),
        (-2.2, -6.0, 1.0),
        (2.2, -6.0, -1.0),
    ];
    for (x, z, way) in legs {
        let foot = at.moved(x, 0.0, z + way * step * 1.6);
        out.solid(&foot, [-1.0, 0.0, -1.0, 2.0, 3.4, 2.0], COAT);
        out.solid(&foot, [-1.1, 0.0, -1.0, 2.2, 1.0, 2.8], SHADE);
    }
    let tail = at.moved(0.0, 7.0, -7.4).nodding(-0.35 + step * 0.12);
    out.solid(&tail, [-0.9, 0.0, -0.9, 1.8, 8.0, 1.8], COAT);
}

fn sitting(out: &mut Blocks, at: &Place, time: f32, wag: f32) {
    out.solid(at, [-4.4, 0.0, -4.5, 8.8, 9.0, 8.0], COAT);
    for x in [-3.4, 0.8] {
        out.solid(at, [x, 0.0, 3.5, 2.6, 1.6, 2.0], SHADE);
    }
    head(out, &at.moved(0.0, 9.4, 0.0).leaning(wag), wag != 0.0);
    let tail = at.moved(3.6, 0.0, -3.0).turned((time * 2.0).sin() * 0.3);
    out.solid(&tail, [0.0, 0.0, -1.0, 7.0, 2.0, 2.0], COAT);
}

fn lying(out: &mut Blocks, at: &Place) {
    out.solid(at, [-8.0, 0.0, -5.0, 16.0, 6.0, 10.0], COAT);
    out.solid(at, [-7.0, 6.0, -4.0, 14.0, 1.0, 8.0], COAT);
    out.solid(at, [-8.0, 0.0, 4.8, 14.0, 2.0, 1.6], SHADE);
    head(out, &at.moved(-6.0, 3.0, 3.4), true);
}
