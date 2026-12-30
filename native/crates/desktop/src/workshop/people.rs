//! The workers: the agents' own pixel figures, given depth.

use super::blocks::{mix, Blocks, Place, Size};
use crate::pane::Kind;

/// What a figure is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Doing {
    #[default]
    Stands,
    Points,
    Types,
    /// In a huddle: leans in, and now and then says something with its hands.
    Talks,
    /// One hand up.
    Asks,
    Sleeps,
    /// Seated, with the arms over the head: the work is done.
    Stretches,
}

/// One moment of a figure.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pose {
    pub doing: Doing,
    pub walks: bool,
    pub cup: bool,
    pub blinks: bool,
    /// Its own clock, in seconds.
    pub time: f32,
    /// How much it speaks now, when it talks by turns with the one beside it.
    pub says: Option<f32>,
}

const CLOUD: [(f32, f32); 9] = [
    (8., 4.),
    (6., 10.),
    (5., 12.),
    (4., 14.),
    (4., 14.),
    (4., 14.),
    (5., 12.),
    (5., 12.),
    (6., 10.),
];
const ARCH: [(u8, u8); 11] = [
    (9, 4),
    (8, 6),
    (8, 6),
    (7, 8),
    (7, 8),
    (6, 10),
    (6, 10),
    (5, 12),
    (5, 12),
    (4, 14),
    (4, 14),
];
const WHITE: u32 = 0xff_ffff;
const INK: u32 = 0x2b_1410;
const CLAY: u32 = 0xd9_7757;

fn ramp(stops: &[u32], part: f32) -> u32 {
    let along = part.clamp(0.0, 0.9999) * (stops.len() - 1) as f32;
    let at = along as usize;
    mix(stops[at], stops[at + 1], along.fract())
}

fn arch_color(x: f32, row: f32) -> u32 {
    let top = ramp(&[0xfb_bc04, 0xea_4335], (x - 7.0) / 7.0);
    let foot = ramp(
        &[0x42_85f4, 0x34_a853, 0x78_78e6, 0x42_85f4],
        (x - 4.0) / 13.0,
    );
    mix(top, foot, ((row - 1.0) / 6.0).clamp(0.0, 1.0))
}

/// The arm, where it hangs, the legs and their colour.
struct Limbs {
    arm: Size,
    arm_color: u32,
    side: f32,
    shoulder: f32,
    legs: &'static [(f32, f32)],
    leg_color: u32,
}

fn limbs(kind: Kind) -> Limbs {
    match kind {
        Kind::Codex => Limbs {
            arm: [-0.6, -1.0, -1.0, 1.2, 2.2, 2.0],
            arm_color: 0x75_90ff,
            side: 7.8,
            shoulder: 5.5,
            legs: &[(-2.5, 0.0), (2.5, 0.0)],
            leg_color: 0x39_41ff,
        },
        Kind::Antigravity => Limbs {
            arm: [-1.2, -0.6, -0.8, 2.4, 1.2, 1.6],
            arm_color: 0x42_85f4,
            side: 6.8,
            shoulder: 6.0,
            legs: &[(-6.0, 0.0), (6.0, 0.0)],
            leg_color: 0x42_85f4,
        },
        Kind::Claude | Kind::Shell => Limbs {
            arm: [-1.0, -1.0, -1.2, 2.0, 2.0, 2.4],
            arm_color: CLAY,
            side: 7.0,
            shoulder: 5.0,
            legs: &[(-4.5, 2.6), (-2.5, -2.6), (2.5, 2.6), (4.5, -2.6)],
            leg_color: CLAY,
        },
    }
}

fn body(out: &mut Blocks, at: &Place, kind: Kind) {
    match kind {
        Kind::Codex => {
            // Two thin slices for each row, half way to the next, so the cloud looks round.
            for half in 0..CLOUD.len() * 2 - 1 {
                let (x, w) = CLOUD[half / 2];
                let (next, wide) = CLOUD[half.div_ceil(2)];
                let (x, w) = ((x + next) / 2.0, (w + wide) / 2.0);
                let row = half as f32 / 2.0;
                let deep = (w * 0.68).max(4.0);
                let color = ramp(&[0xb1_a7ff, 0x7a_9dff, 0x39_41ff], row / 8.0);
                let size = [x - 11.0, 10.5 - row, -deep / 2.0, w, 0.52, deep];
                out.part(at, size, color);
                let size = [
                    x - 10.4,
                    10.5 - row,
                    -deep / 2.0 - 0.5,
                    w - 1.2,
                    0.52,
                    deep + 1.0,
                ];
                out.part(at, size, color);
            }
        }
        Kind::Antigravity => {
            for (row, (from, w)) in (0u8..).zip(ARCH) {
                for x in from..from + w {
                    let open = row >= 8 && x > 17 - row && x < row + 4;
                    if !open {
                        let (x, row) = (f32::from(x), f32::from(row));
                        let size = [x - 11.0, 12.0 - row, -2.6, 1.0, 1.02, 5.2];
                        out.part(at, size, arch_color(x, row));
                    }
                }
            }
        }
        Kind::Claude | Kind::Shell => {
            out.solid(at, [-6.0, 2.6, -4.0, 12.0, 7.4, 8.0], CLAY);
            out.solid(at, [-6.0, 2.0, -4.0, 12.0, 0.6, 8.0], 0xb9_5f43);
            for x in [-5.3, 3.7] {
                out.solid(at, [x, 4.5, 3.6, 1.6, 0.9, 0.55], 0xee_9a80);
            }
        }
    }
}

fn eyes(out: &mut Blocks, at: &Place, kind: Kind, shut: bool) {
    let (cells, color): (&[Size], u32) = match (kind, shut) {
        (Kind::Codex, true) => (
            &[[-4., 5.4, 4.7, 3., 1., 0.8], [1., 5.4, 4.7, 3., 1., 0.8]],
            WHITE,
        ),
        (Kind::Codex, false) => (
            &[
                [-4., 7., 4.7, 1., 1., 0.8],
                [-3., 6., 4.7, 1., 1., 0.8],
                [-4., 5., 4.7, 1., 1., 0.8],
                [0., 5., 4.7, 4., 1., 0.8],
            ],
            WHITE,
        ),
        (Kind::Antigravity, true) => (
            &[
                [-3.6, 7.4, 2.6, 2.2, 0.8, 0.5],
                [1.4, 7.4, 2.6, 2.2, 0.8, 0.5],
            ],
            WHITE,
        ),
        (Kind::Antigravity, false) => (
            &[[-3., 7., 2.6, 1.1, 2., 0.5], [2., 7., 2.6, 1.1, 2., 0.5]],
            WHITE,
        ),
        (Kind::Claude | Kind::Shell, true) => (
            &[[-4.4, 6.4, 4., 2., 0.8, 0.4], [2.4, 6.4, 4., 2., 0.8, 0.4]],
            INK,
        ),
        (Kind::Claude | Kind::Shell, false) => (
            &[[-4., 6., 4., 1.2, 2., 0.4], [2.8, 6., 4., 1.2, 2., 0.4]],
            INK,
        ),
    };
    for cell in cells {
        out.lit(at, *cell, color);
    }
    // A glint, so the eyes look alive.
    if color == INK && !shut {
        for x in [-3.9, 2.9] {
            out.lit(at, [x, 7.2, 4.3, 0.5, 0.5, 0.2], WHITE);
        }
    }
}

/// Whose turn it is in a huddle: each has a clock of its own.
fn speaks(time: f32) -> bool {
    (time * 0.9).sin() > 0.35
}

/// The headset of a worker at work.
fn headset(out: &mut Blocks, at: &Place, kind: Kind) {
    let (half, top) = match kind {
        Kind::Codex => (7.3, 11.1),
        Kind::Antigravity => return,
        Kind::Claude | Kind::Shell => (6.1, 10.1),
    };
    let dark = 0x2b_3138;
    out.solid(
        at,
        [-half - 0.6, top, -0.7, half * 2.0 + 1.2, 0.7, 1.4],
        dark,
    );
    for side in [-1.0f32, 1.0] {
        let x = side * (half + 0.3);
        out.solid(at, [x - 0.4, 7.4, -0.5, 0.8, top - 7.0, 1.0], dark);
        out.solid(at, [x - 0.7, 6.2, -1.5, 1.4, 3.2, 3.0], 0x3a_434c);
    }
    out.solid(at, [half - 0.1, 5.4, 1.0, 0.5, 0.5, 4.0], dark);
}

fn arms(out: &mut Blocks, at: &Place, limbs: &Limbs, pose: &Pose, step: f32) {
    for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let (mut x, mut y, mut z) = (side * limbs.side, limbs.shoulder, 0.0);
        let right = i == 1;
        if pose.doing == Doing::Types {
            z = 2.4;
            let down = (pose.time * 17.0 + side * 1.3).sin() > 0.0;
            y += if down { 0.8 } else { -0.3 };
        } else if pose.doing == Doing::Points && right {
            z = 4.8;
            y -= 0.6;
        } else if pose.doing == Doing::Talks {
            z = 1.8;
            if speaks(pose.time) {
                y += 1.6 + (pose.time * 9.0 + side * 1.6).sin() * 1.3;
            }
        } else if pose.doing == Doing::Asks && right {
            y += 6.0 + (pose.time * 7.0).sin() * 0.9;
            x += 1.4;
        } else if pose.cup && right {
            z = 2.0;
            y += 1.0;
        } else if pose.walks {
            z = side * step * 1.6;
        }
        out.solid(&at.moved(x, y, z), limbs.arm, limbs.arm_color);
    }
}

/// Draws one figure standing at `at`, looking along its third axis.
pub fn person(out: &mut Blocks, at: Place, kind: Kind, pose: &Pose) {
    let limbs = limbs(kind);
    let sleeps = pose.doing == Doing::Sleeps;
    let step = if pose.walks {
        (pose.time * 11.0).sin()
    } else {
        0.0
    };
    let mut rise = match (pose.walks, sleeps) {
        (true, _) => step.abs() * 0.9,
        (false, true) => -1.8 + (pose.time * 1.6).sin() * 0.25,
        (false, false) => (pose.time * 2.2).sin() * 0.18,
    };
    if kind == Kind::Antigravity && !sleeps {
        rise += 1.4;
    }
    let mut trunk = at.moved(0.0, rise, 0.0);
    if sleeps {
        trunk = trunk.leaning(0.1);
    } else if pose.doing == Doing::Types {
        trunk = trunk.nodding(0.1);
    } else if pose.doing == Doing::Talks {
        let nod = if speaks(pose.time) {
            (pose.time * 8.0).sin() * 0.05
        } else {
            0.0
        };
        trunk = trunk.nodding(0.16 + nod);
    }
    body(out, &trunk, kind);
    eyes(out, &trunk, kind, sleeps || pose.blinks);
    if pose.doing == Doing::Types {
        headset(out, &trunk, kind);
    }
    arms(out, &trunk, &limbs, pose, step);
    if !sleeps {
        for (i, (x, z)) in limbs.legs.iter().enumerate() {
            let way = if i % 2 == 0 { 1.0 } else { -1.0 };
            let up = (way * step).max(0.0) * 1.3;
            let foot = [-0.6, 0.0, -0.6, 1.2, 2.3, 1.2];
            let leg = at.moved(*x, up, *z);
            out.solid(&leg, foot, limbs.leg_color);
            let shoe = mix(limbs.leg_color, 0x1c_1420, 0.45);
            out.solid(&leg, [-0.8, 0.0, -0.8, 1.6, 0.8, 2.2], shoe);
        }
    }
    if pose.cup {
        cup(out, &at.moved(9.0, 6.0, 3.0));
    }
}

/// The laptop somebody works on while they stand: low enough to leave their face free.
pub fn laptop(out: &mut Blocks, at: &Place) {
    const METAL: u32 = 0x6b_747d;
    out.solid(at, [-4.0, 1.2, 6.0, 8.0, 0.6, 4.6], METAL);
    let lid = at.moved(0.0, 1.7, 10.6).nodding(0.55);
    out.solid(&lid, [-4.0, 0.0, -0.5, 8.0, 4.6, 0.6], METAL);
    out.lit(&lid, [-3.5, 0.5, -0.62, 7.0, 3.7, 0.12], 0x18_302a);
    let rows = [
        (5.4, 0x5f_e0b0),
        (4.1, 0x8f_b7ff),
        (6.2, 0xf2_c14e),
        (3.6, 0x5f_e0b0),
    ];
    for (row, (long, color)) in (0u8..).zip(rows) {
        let up = 1.0 + f32::from(row) * 0.8;
        out.lit(&lid, [-3.2, up, -0.7, long, 0.4, 0.1], color);
    }
}

pub fn cup(out: &mut Blocks, at: &Place) {
    out.solid(at, [-1.4, 0.0, -1.4, 2.8, 2.8, 2.8], 0xef_e6d6);
    out.solid(at, [-1.0, 2.6, -1.0, 2.0, 0.4, 2.0], 0x6b_4429);
}

/// A to-do step: a brown crate, or a green box once it is done.
pub fn step_box(out: &mut Blocks, at: &Place, done: bool) {
    let (side, tape, band) = if done {
        (0x2f_a777, 0x6f_e3b4, 0x1e_7a56)
    } else {
        (0xc4_8f5b, 0xa0_6f42, 0xa0_6f42)
    };
    out.solid(at, [-3.0, 0.0, -3.0, 6.0, 6.0, 6.0], side);
    out.solid(at, [-0.5, 0.1, -3.1, 1.0, 6.0, 6.2], tape);
    out.solid(at, [-3.05, 2.5, -3.05, 6.1, 0.8, 6.1], band);
    if !done {
        out.solid(at, [0.9, 3.7, 2.8, 1.7, 1.2, 0.3], 0xf3_eadb);
    }
}
