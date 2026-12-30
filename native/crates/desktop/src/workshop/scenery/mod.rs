//! What stands round the building: land, a sky and a few things that move. Built once for each choice.

mod city;
mod desert;
mod sea;
mod snow;
mod space;

use super::blocks::{Blocks, NUMBERS};
use super::choice::Scenery;
use super::looks::{steps, Glow, Lamp, Lights, Mason};
use super::math::V3;

/// The sky: its colours, where far things fade into it, its stars and its sun or moon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    pub zenith: u32,
    pub horizon: u32,
    /// The colour under the horizon, which far things fade to.
    pub fog: u32,
    /// Where the fading starts and where it is whole.
    pub reach: (f32, f32),
    /// 0 none, 1 over the land, 2 all round.
    pub stars: f32,
    pub orb: Option<u32>,
}

impl Sky {
    fn new(zenith: u32, horizon: u32, fog: u32) -> Self {
        Self {
            zenith,
            horizon,
            fog,
            reach: (520.0, 2700.0),
            stars: 0.0,
            orb: None,
        }
    }

    /// The same sky by night: stars and a moon.
    fn night(zenith: u32, horizon: u32, fog: u32) -> Self {
        Self {
            stars: 1.0,
            orb: Some(0xf7_ebc0),
            ..Self::new(zenith, horizon, fog)
        }
    }
}

/// How something moves by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Falls,
    Bobs,
    Blinks,
    Drifts,
}

impl Motion {
    /// How far along and up it has gone at `time`, and how bright it is.
    fn at(self, time: f32, phase: f32) -> (f32, f32, f32) {
        match self {
            Self::Falls => {
                let down = (time * 7.0 + phase * 260.0) % 260.0;
                ((time * 0.5 + phase * 50.0).sin() * 5.0, -down, 1.0)
            }
            Self::Bobs => {
                let up = (time * 0.9 + phase * std::f32::consts::TAU).sin() * 1.2;
                (0.0, up, 1.0)
            }
            Self::Blinks => (0.0, 0.0, 0.62 + 0.38 * (time * 0.7 + phase * 60.0).sin()),
            Self::Drifts => ((time * 4.0 + phase * 1800.0) % 1800.0, 0.0, 1.0),
        }
    }
}

/// The blocks that move by themselves, in runs that move together.
#[derive(Debug, Clone, Default)]
pub struct Adrift {
    blocks: Blocks,
    runs: Vec<(Motion, f32, usize)>,
}

impl Adrift {
    fn add(&mut self, how: Motion, phase: f32, blocks: &Blocks) {
        self.runs.push((how, phase, blocks.count()));
        self.blocks.0.extend_from_slice(&blocks.0);
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.blocks.count()
    }

    /// Puts them into `out` where they are at `time`.
    pub fn draw(&self, out: &mut Blocks, time: f32) {
        let mut from = out.0.len();
        out.0.extend_from_slice(&self.blocks.0);
        for (how, phase, count) in &self.runs {
            let (along, up, bright) = how.at(time, *phase);
            let end = from + count * NUMBERS;
            for block in out.0[from..end].as_chunks_mut::<NUMBERS>().0 {
                block[3] += along;
                block[7] += up;
                for part in &mut block[12..15] {
                    *part *= bright;
                }
            }
            from = end;
        }
    }
}

/// Everything round a building.
#[derive(Debug, Clone)]
pub struct Round {
    pub blocks: Blocks,
    pub adrift: Adrift,
    pub lights: Lights,
    pub sky: Sky,
}

/// The land while it is laid.
struct Land {
    m: Mason,
    adrift: Adrift,
    lights: Lights,
    /// How high the ground lies, how wide the building is, and the hour.
    gy: f32,
    wide: f32,
    day: bool,
}

impl Land {
    /// How much wider the building is than the two rooms the land was laid out for.
    fn more(&self) -> f32 {
        self.wide - 364.0
    }

    /// Where something stands that was to the right of the middle of those two rooms.
    fn r(&self, x: f32) -> f32 {
        if x > 182.0 {
            x + self.more()
        } else {
            x
        }
    }

    /// Whether a place is clear of the building.
    fn outside(&self, x: f32, z: f32) -> bool {
        x < -16.0 || x > self.wide + 16.0 || !(-16.0..=164.0).contains(&z)
    }

    fn ground(&mut self, color: u32) {
        let all = [-4200.0, self.gy - 8.0, -4200.0, 8400.0, 8.0, 8400.0];
        self.m.b(all, color);
    }

    /// Whatever `lay` puts down moves together.
    fn moving(&mut self, how: Motion, phase: f32, lay: impl FnOnce(&mut Mason)) {
        let mut part = Mason::far();
        lay(&mut part);
        self.adrift.add(how, phase, &part.out);
    }

    fn glow(&mut self, at: V3, size: f32, color: u32, strength: (f32, f32)) {
        self.lights.glows.push(Glow {
            at,
            size,
            color,
            strength,
        });
    }

    /// A lamp that is on by night only.
    fn night_lamp(&mut self, at: V3, color: u32, bright: f32, reach: f32) {
        if !self.day {
            self.lights.lamps.push(Lamp {
                at,
                color,
                bright: (bright, bright),
                reach,
            });
        }
    }

    /// A mound with eight sides, in steps. `shape` is its radius, its height and how many steps.
    fn mound(&mut self, at: V3, shape: (f32, f32, u8), turn: f32, color: impl Fn(f32) -> u32) {
        let (reach, high, count) = shape;
        let wide = |i: f32| reach * (1.0 - i / f32::from(count)).powf(0.75);
        self.m.at(at, [turn, 0.0, 0.0], |m| {
            for i in steps(count) {
                let (a, step) = (wide(i), high / f32::from(count));
                let top = wide(i + 1.0) / a;
                let up = high * i / f32::from(count);
                let across = [-a, up, -a * 0.92, a * 2.0, step, a * 1.84];
                m.tp(across, color(i), [top, top]);
                m.at([0.0, up, 0.0], [0.785, 0.0, 0.0], |m| {
                    let turned = [-a * 0.92, 0.0, -a, a * 1.84, step, a * 2.0];
                    m.tp(turned, color(i), [top, top]);
                });
            }
        });
    }

    /// A pine, `size` times as large, with snow on it or without.
    fn pine(&mut self, x: f32, z: f32, size: f32, snow: bool) {
        let (gy, s) = (self.gy, size);
        let trunk = [x - 1.2 * s, gy, z - 1.2 * s, 2.4 * s, 7.0 * s, 2.4 * s];
        self.m.b(trunk, 0x5a_4030);
        for i in steps(3) {
            let wide = (15.0 - i * 3.6) * s;
            let up = gy + (5.0 + i * 8.0) * s;
            let green = if i == 1.0 { 0x35_6a50 } else { 0x2f_5d48 };
            let boughs = [x - wide / 2.0, up, z - wide / 2.0, wide, 10.0 * s, wide];
            self.m.tp(boughs, green, [0.28, 0.28]);
            if snow {
                let cap = [
                    x - wide * 0.3,
                    up + 6.6 * s,
                    z - wide * 0.3,
                    wide * 0.6,
                    3.6 * s,
                    wide * 0.6,
                ];
                self.m.tp(cap, 0xf4_f7fb, [0.2, 0.2]);
            }
        }
    }

    /// A palm, `high` to its crown.
    fn palm(&mut self, x: f32, z: f32, high: f32) {
        let gy = self.gy;
        for i in steps(6) {
            let bark = if i % 2.0 > 0.5 { 0x9a_7a4e } else { 0x8a_6a42 };
            let part = [
                x - 1.6 + i * 0.7,
                gy + i * high / 6.0,
                z - 1.6,
                3.2,
                high / 6.0 + 0.3,
                3.2,
            ];
            self.m.b(part, bark);
        }
        for i in steps(6) {
            self.m
                .at([x + 3.0, gy + high, z], [i * 1.05 + 0.2, 0.0, 0.3], |m| {
                    m.b([0.0, 0.0, -2.0, 10.0, 0.8, 4.0], 0x3f_9a52);
                    m.at([10.0, 0.0, 0.0], [0.0, 0.0, -0.85], |m| {
                        m.tp([0.0, 0.0, -2.0, 11.0, 0.8, 4.0], 0x2f_8546, [1.0, 0.4]);
                    });
                });
        }
    }

    /// A cloud that drifts, `size` times as large.
    fn cloud(&mut self, [x, y, z]: V3, size: f32, phase: f32) {
        let s = size;
        self.moving(Motion::Drifts, phase, |m| {
            m.lit([x, y, z, 60.0 * s, 10.0 * s, 30.0 * s], 0xff_ffff);
            let upper = [
                x + 12.0 * s,
                y + 8.0 * s,
                z + 4.0 * s,
                34.0 * s,
                9.0 * s,
                22.0 * s,
            ];
            m.lit(upper, 0xff_ffff);
            let side = [
                x - 16.0 * s,
                y + 2.0 * s,
                z + 6.0 * s,
                30.0 * s,
                6.0 * s,
                18.0 * s,
            ];
            m.lit(side, 0xf4_f8fc);
        });
    }
}

/// What stands round a building that starts at `left` and is `wide` across, whose ground lies at `ground`, or nothing.
pub fn round(scenery: Scenery, ground: f32, (left, wide): (f32, f32), day: bool) -> Option<Round> {
    let mut land = Land {
        m: Mason::far(),
        adrift: Adrift::default(),
        lights: Lights::default(),
        gy: ground,
        wide,
        day,
    };
    let sky = match scenery {
        Scenery::None => return None,
        Scenery::City => city::build(&mut land),
        Scenery::Snow => snow::build(&mut land),
        Scenery::Desert => desert::build(&mut land),
        Scenery::Sea => sea::build(&mut land),
        Scenery::Space => space::build(&mut land),
    };
    // It was laid round a building that starts at 0.
    land.m.out.shift(left);
    land.adrift.blocks.shift(left);
    for lamp in &mut land.lights.lamps {
        lamp.at[0] += left;
    }
    for glow in &mut land.lights.glows {
        glow.at[0] += left;
    }
    Some(Round {
        blocks: land.m.out,
        adrift: land.adrift,
        lights: land.lights,
        sky,
    })
}
