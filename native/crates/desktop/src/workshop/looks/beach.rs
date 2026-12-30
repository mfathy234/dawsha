//! Beach hut: painted planks on stilts over sand, thatch, rope and a palm.

use super::mason::{pick, steps, Mason};
use super::{Front, Roof, Style, Wall, DEPTH, LOWER, ROOM};
use crate::workshop::blocks::{chance, mix, Blocks, Place};
use crate::workshop::building::Spot;
use crate::workshop::math::V3;

const CREAM: u32 = 0xf4_efe2;
const WHITE: u32 = 0xf4_f1ea;
const SHELL: u32 = 0xe9_e2d0;
const DRIFT: u32 = 0xb8_9a6a;
const STRAW: u32 = 0xc9_a85a;
const BAND: u32 = 0xa8_843e;
const POST: u32 = 0x7a_5a3c;
const TURQ: u32 = 0x2f_b5b0;
const SEA: u32 = 0x3f_a7c9;
const BLUE: u32 = 0x3a_6f8f;
const CORAL: u32 = 0xe8_5a4a;
const SUN: u32 = 0xf2_b84b;
const ORANGE: u32 = 0xf0_8a4a;
const WOOD: [u32; 6] = [DRIFT, POST, 0x8a_6a48, 0xd8_c39a, 0xcd_b68a, 0xa8_8a5c];

pub struct Beach;

/// A parasol: its pole's foot, how high the pole is, and how wide the cloth.
fn parasol(m: &mut Mason, [x, y, z]: V3, high: f32, wide: f32, color: u32) {
    let half = wide / 2.0;
    let deep = wide * 5.0 / 22.0;
    m.b([x - 0.5, y, z - 0.5, 1.0, high, 1.0], WHITE);
    let top = y + high - deep * 0.4;
    m.tp(
        [x - half, top, z - half, wide, deep, wide],
        color,
        [0.06, 0.06],
    );
    m.at([x, top + 0.1, z], [0.785, 0.0, 0.0], |m| {
        m.tp([-half, 0.0, -half, wide, deep, wide], WHITE, [0.06, 0.06]);
    });
}

/// A shutter that stands open into the room.
fn shutter(m: &mut Mason) {
    m.b([0.0, 0.0, 0.0, 10.0, 20.0, 0.8], TURQ);
    for i in steps(5) {
        m.b([0.8, 1.6 + i * 3.6, 0.8, 8.4, 1.6, 0.3], 0x52_c8c2);
    }
}

fn window(m: &mut Mason, wx: f32, wall: &Wall) {
    m.all(&[
        ([wx - 1.2, 12.8, -0.4, 23.4, 1.2, 1.6], TURQ),
        ([wx - 1.2, 34.0, -0.4, 23.4, 1.2, 1.6], TURQ),
        ([wx - 1.2, 12.8, -0.4, 1.2, 22.4, 1.6], TURQ),
        ([wx + 21.0, 12.8, -0.4, 1.2, 22.4, 1.6], TURQ),
    ]);
    if !wall.board {
        m.at([wx, 14.0, 1.2], [-1.95, 0.0, 0.0], shutter);
        m.at([wx + 21.0, 14.0, 1.2], [-1.19, 0.0, 0.0], shutter);
    }
    if wall.open {
        return;
    }
    if wall.day {
        m.lit([wx, 14.0, -0.1, 21.0, 20.0, 0.2], 0x9f_d4ee);
        m.lit([wx, 14.0, 0.0, 21.0, 7.0, 0.3], SEA);
        m.lit([wx + 13.0, 26.0, 0.0, 4.0, 4.0, 0.3], 0xff_f0b0);
    } else {
        m.lit([wx, 14.0, -0.1, 21.0, 20.0, 0.2], 0x16_264a);
        m.lit([wx, 14.0, 0.0, 21.0, 7.0, 0.3], 0x1d_3a66);
        m.lit([wx + 13.0, 26.0, 0.0, 4.0, 4.0, 0.3], 0xf7_ebc0);
        m.lit([wx + 12.0, 19.6, 0.1, 6.0, 0.6, 0.3], 0x5f_7fb0);
    }
}

/// What lies on the sand: steps down to it, shells and a starfish.
fn on_the_sand(m: &mut Mason, wide: f32) {
    for i in steps(4) {
        let step = [wide + 6.0 + i * 5.0, -8.0 - i * 4.6, 66.0, 5.0, 1.2, 16.0];
        m.b(step, DRIFT);
    }
    m.b([wide + 25.0, -24.0, 66.0, 1.0, 10.0, 1.0], POST);
    m.b([wide + 25.0, -24.0, 81.0, 1.0, 10.0, 1.0], POST);
    let shells = [
        (40.0, 172.0, 0xf2_b8b0),
        (150.0, 178.0, WHITE),
        (250.0, 170.0, 0xf2_b8b0),
        (330.0, 176.0, WHITE),
    ];
    for (x, z, color) in shells {
        if x < wide {
            m.b([x, -24.0, z, 3.0, 1.0, 3.0], color);
        }
    }
    m.b([96.0, -24.0, 174.0, 7.0, 0.8, 2.2], ORANGE);
    m.b([98.4, -24.0, 171.6, 2.2, 0.8, 7.0], ORANGE);
}

/// The crossed legs of the desk.
fn trestle(m: &mut Mason, x: f32, z: f32) {
    for px in [x - 17.0, x + 15.0] {
        for tip in [0.3, -0.3] {
            m.at([px, 9.0, z + 16.0], [0.0, tip, 0.0], |m| {
                m.b([0.0, -9.5, -0.6, 2.0, 9.5, 1.2], DRIFT);
            });
        }
        m.b([px, 4.0, z + 13.4, 2.0, 0.9, 5.2], DRIFT);
    }
    m.b([x - 15.0, 5.4, z + 15.6, 30.0, 0.9, 0.9], DRIFT);
}

impl Style for Beach {
    fn lamp(&self) -> u32 {
        0xff_c070
    }
    fn ground(&self) -> f32 {
        -30.0
    }
    fn bed(&self) -> f32 {
        1.9
    }
    fn wall(&self, color: u32) -> u32 {
        mix(color, CREAM, 0.5)
    }
    fn lounge_wall(&self) -> u32 {
        0x7f_c4b8
    }
    fn wood(&self) -> &'static [u32] {
        &WOOD
    }
    fn roof_colors(&self) -> Roof {
        Roof {
            ceiling: STRAW,
            rail: 0xb8_944a,
            beam: 0xd9_c08a,
            cord: SHELL,
            shade: BLUE,
            bulb: 0xff_e2a0,
        }
    }
    fn front_colors(&self) -> Front {
        Front {
            cap: STRAW,
            end: SHELL,
            door: TURQ,
            knob: SUN,
        }
    }

    fn base(&self, m: &mut Mason, wide: f32, _round: crate::workshop::Scenery) {
        m.b([-6.0, -4.0, -8.0, wide + 12.0, 4.0, 164.0], 0xcd_b68a);
        m.b([-4.0, -6.0, -6.0, wide + 8.0, 2.0, 160.0], 0x8a_6a48);
        let mut x = 0.0;
        while x <= wide {
            for z in [-4.0, 72.0, 150.0] {
                m.b([x - 2.5, -24.0, z - 2.5, 5.0, 18.0, 5.0], POST);
            }
            x += 91.0;
        }
        let sand = [-40.0, -30.0, -36.0, wide + 80.0, 6.0, 224.0];
        m.tp(sand, 0xe6_d3a3, [0.93, 0.9]);
        on_the_sand(m, wide);
    }

    fn floor(&self, m: &mut Mason, x: f32, z: f32, _wide: f32) {
        for i in steps(24) {
            let cut = 20.0 + chance(i * 2.7 + x + z) * 22.0;
            let near = mix(0xdc_c9a0, 0xc9_b388, chance(i * 3.3 + z + x));
            let far = mix(0xdc_c9a0, 0xc9_b388, chance(i * 5.9 + z + x));
            m.b([x + i * 7.5, 0.0, z, 7.1, 0.3, cut - 0.3], near);
            m.b([x + i * 7.5, 0.0, z + cut, 7.1, 0.3, 62.0 - cut], far);
        }
    }

    fn corridor(&self, m: &mut Mason, wide: f32) {
        for r in steps(4) {
            let plank = [0.0, 0.0, 62.0 + r * 6.0, wide, 0.3, 5.7];
            m.b(plank, pick([0xa8_8a5c, DRIFT], r));
        }
    }

    /// A drinks cart under a parasol.
    fn cart(&self, m: &mut Mason, x: f32) {
        m.b([x + 1.0, 2.0, 73.0, 22.0, 8.0, 8.0], SEA);
        m.b([x + 1.0, 5.0, 72.8, 22.0, 1.4, 8.4], WHITE);
        m.b([x, 10.0, 72.0, 24.0, 1.2, 10.0], WHITE);
        m.wheel([x + 5.0, 2.6, 81.0], 2.6, 0x3a_3d42);
        m.wheel([x + 19.0, 2.6, 81.0], 2.6, 0x3a_3d42);
        parasol(m, [x + 12.0, 11.0, 77.0], 20.0, 22.0, SUN);
        m.b([x + 3.0, 11.2, 74.0, 3.0, 2.6, 3.0], POST);
        m.b([x + 4.2, 13.8, 75.2, 0.4, 2.4, 0.4], 0xf0_7a9a);
        m.b([x + 16.0, 11.2, 74.0, 1.6, 4.4, 1.6], 0x5f_ae6a);
        m.b([x + 18.6, 11.2, 75.0, 1.6, 4.0, 1.6], ORANGE);
    }

    /// A swimming ring with a towel in it.
    fn cushion(&self, m: &mut Mason, x: f32, z: f32) {
        m.all(&[
            ([x - 12.0, 0.3, z - 8.0, 24.0, 3.0, 4.0], CORAL),
            ([x - 12.0, 0.3, z + 3.0, 24.0, 3.0, 4.0], CORAL),
            ([x - 12.0, 0.3, z - 4.0, 4.0, 3.0, 7.0], WHITE),
            ([x + 8.0, 0.3, z - 4.0, 4.0, 3.0, 7.0], WHITE),
            ([x - 8.0, 0.3, z - 4.0, 16.0, 1.8, 7.0], SUN),
        ]);
    }

    fn back(&self, m: &mut Mason, wall: &Wall) {
        let x = wall.x;
        for i in steps(26) {
            let px = x - 2.0 + i * 7.0;
            let paint = pick([CREAM, wall.color, SHELL], i);
            if (12.0..=14.0).contains(&i) {
                m.b([px, 0.0, -3.0, 6.8, 14.0, 3.0], paint);
                m.b([px, 34.0, -3.0, 6.8, 6.0, 3.0], paint);
            } else {
                let board = if i == 25.0 { 5.0 } else { 6.8 };
                m.b([px, 0.0, -3.0, board, 40.0, 3.0], paint);
            }
        }
        m.b([x - 2.0, 40.0, -4.0, ROOM, 2.0, 5.4], STRAW);
        for i in steps(36) {
            let high = 2.0 + chance(i * 1.9 + x) * 2.6;
            let straw = mix(STRAW, 0xb0_8a3e, chance(i + x));
            m.b(
                [x - 2.0 + i * 5.06, 40.0 - high, 1.2, 4.7, high, 0.6],
                straw,
            );
        }
        m.b([x - 2.0, 0.0, -0.1, ROOM, 2.4, 0.7], 0x8a_6a48);
        window(m, x + 82.0, wall);
    }

    /// A lifebuoy on a nail.
    fn art(&self, m: &mut Mason, x: f32) {
        let parts = [
            (0.0, 16.0, 3.4, 3.4, CORAL),
            (8.6, 16.0, 3.4, 3.4, CORAL),
            (0.0, 24.6, 3.4, 3.4, CORAL),
            (8.6, 24.6, 3.4, 3.4, CORAL),
            (3.4, 16.0, 5.2, 3.4, WHITE),
            (3.4, 24.6, 5.2, 3.4, WHITE),
            (0.0, 19.4, 3.4, 5.2, WHITE),
            (8.6, 19.4, 3.4, 5.2, WHITE),
        ];
        for (along, up, wide, high, color) in parts {
            m.b([x + along, up, -0.1, wide, high, 1.2], color);
        }
        m.b([x + 5.6, 28.0, -0.1, 0.8, 3.0, 0.6], SHELL);
    }

    /// Posts with a rope that hangs between them.
    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        let posts = (long / 19.5).round();
        let gap = (long - 2.0) / posts;
        for i in steps(posts as u8 + 1) {
            m.b([from + i * gap, 0.0, 60.0, 2.0, 9.0, 2.0], DRIFT);
            m.b([from + i * gap - 0.2, 9.0, 59.8, 2.4, 1.0, 2.4], WHITE);
        }
        let rope = [
            0.0,
            -0.35,
            -0.3,
            (gap - 2.0) / 2.0 / 0.16_f32.cos(),
            0.7,
            0.6,
        ];
        for i in steps(posts as u8) {
            let x = from + i * gap + 2.0;
            m.at([x, 7.6, 61.0], [0.0, 0.0, -0.16], |m| m.b(rope, SHELL));
            let back = [0.0, 0.0, std::f32::consts::PI + 0.16];
            m.at([x + gap - 2.0, 7.6, 61.0], back, |m| m.b(rope, SHELL));
        }
    }

    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        let z = wall.z;
        for (from, wide) in [(wall.x - 2.0, 80.0), (wall.x + 102.0, 76.0)] {
            let planks = (wide / 5.0_f32).round();
            for i in steps(planks as u8) {
                let plank = [
                    from + i * wide / planks,
                    0.0,
                    z - 2.0,
                    wide / planks - 0.3,
                    8.0,
                    2.0,
                ];
                m.b(plank, pick([wall.color, CREAM], i));
            }
            m.b([from, 8.0, z - 2.4, wide, 0.8, 2.8], DRIFT);
            for p in steps(3) {
                let px = from + p * (wide - 2.0) / 2.0;
                m.b([px, 8.8, z - 1.8, 2.0, 28.4, 1.6], STRAW);
                m.b([px - 0.2, 18.0, z - 2.0, 2.4, 0.8, 2.0], BAND);
                m.b([px - 0.2, 28.0, z - 2.0, 2.4, 0.8, 2.0], BAND);
            }
            m.b([from, 36.8, z - 2.0, wide, 1.6, 2.0], 0xb8_944a);
            m.b([from + 2.0, 33.2, z - 1.5, wide - 4.0, 3.4, 1.8], 0xd9_c08a);
            for part in [0.2, 0.8] {
                m.b(
                    [from + wide * part, 32.8, z - 1.7, 0.8, 4.2, 2.2],
                    0x8a_6a48,
                );
            }
        }
    }

    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        for i in steps(12) {
            let pale = [x - 3.0, 0.0, z + i * 5.17, 2.0, 7.0 + i % 2.0, 4.9];
            m.b(pale, pick([0x8f_d0d6, CREAM], i));
        }
    }

    fn curb(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, DEPTH - 1.0, wide, 2.4, 2.0], DRIFT);
    }

    /// A striped towel, and sandals beside it.
    fn rug(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        for i in steps(8) {
            let stripe = [x - 28.0 + i * 7.0, 0.3, z + 16.0, 7.0, 0.3, 40.0];
            m.b(stripe, pick([rug, WHITE], i));
        }
        m.b([x + 30.0, 0.3, z + 44.0, 2.6, 0.6, 6.0], ORANGE);
        m.b([x + 33.6, 0.3, z + 45.0, 2.6, 0.6, 6.0], ORANGE);
    }

    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, _rug: u32) {
        m.b([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], 0xcd_b68a);
        if upper {
            m.b([x - 16.0, 29.2, z + 3.6, 0.5, 10.8, 0.5], SHELL);
            m.b([x + 15.5, 29.2, z + 3.6, 0.5, 10.8, 0.5], SHELL);
        } else {
            m.b([x - 17.6, 0.0, z + 1.4, 1.4, 28.0, 1.4], STRAW);
            m.b([x + 16.2, 0.0, z + 1.4, 1.4, 28.0, 1.4], STRAW);
        }
    }

    fn desk(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        m.b([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], 0xd8_c39a);
        m.b([x - 22.0, 10.4, z + 15.8, 44.0, 0.04, 0.3], DRIFT);
        trestle(m, x, z);
        m.b([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], WHITE);
        m.b([x - 5.5, 0.3, z + 1.5, 11.0, 8.4, 8.0], STRAW);
        for i in steps(3) {
            m.b([x - 5.7, 2.0 + i * 2.4, z + 1.3, 11.4, 0.6, 8.4], BAND);
        }
        m.b([x - 6.0, 8.6, z + 1.0, 12.0, 0.9, 9.0], rug);
    }

    /// The back of a deck chair.
    fn chair(&self, m: &mut Mason, x: f32, z: f32, cloth: u32) {
        m.at([x, 9.4, z + 3.4], [0.0, -0.25, 0.0], |m| {
            m.b([-6.0, 0.0, -0.6, 1.0, 13.0, 1.0], DRIFT);
            m.b([5.0, 0.0, -0.6, 1.0, 13.0, 1.0], DRIFT);
            for i in steps(4) {
                let band = [-5.0, 1.0 + i * 3.0, -0.3, 10.0, 3.0, 0.4];
                m.b(band, pick([cloth, WHITE], i));
            }
            m.b([-6.0, 12.6, -0.6, 12.0, 1.0, 1.0], DRIFT);
        });
    }

    fn things(&self, m: &mut Mason, x: f32, z: f32, _aisle: bool) {
        m.all(&[
            ([x - 12.4, 10.4, z + 12.4, 2.4, 2.8, 2.4], SEA),
            ([x - 12.0, 12.6, z + 12.9, 0.4, 2.6, 0.4], 0xf2_c14e),
            ([x - 11.2, 12.6, z + 13.4, 0.4, 2.1, 0.4], 0xe0_4b3c),
            ([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], 0x2c_3238),
            ([x - 13.4, 10.4, z + 17.4, 2.6, 1.0, 2.6], 0xf2_b8b0),
            ([x + 11.2, 10.4, z + 11.6, 3.0, 2.6, 3.0], POST),
            ([x + 12.4, 13.0, z + 12.8, 0.4, 2.6, 0.4], 0xf0_7a9a),
            ([x - 18.0, 10.8, z + 14.4, 3.0, 0.5, 1.0], 0x2c_3238),
        ]);
    }

    /// A storm lantern.
    fn lamp_stand(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 16.0, 10.4, z + 13.0, 4.0, 1.0, 4.0], BLUE);
        m.tp([x + 16.0, 16.2, z + 13.0, 4.0, 1.6, 4.0], BLUE, [0.5, 0.5]);
        m.b([x + 17.6, 17.8, z + 14.8, 0.8, 1.8, 0.4], BLUE);
    }

    fn lamp_head(&self, out: &mut Blocks, x: f32, z: f32, on: bool) {
        let glass = [x + 16.6, 11.4, z + 13.6, 2.8, 4.8, 2.8];
        if on {
            out.lit(&Place::HERE, glass, 0xff_e2a0);
        } else {
            out.solid(&Place::HERE, glass, 0xbf_ae8a);
        }
    }

    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x + 18.0, 14.0, z + 16.0]
    }

    /// A little palm.
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 4.0, 0.0, z - 4.0, 8.0, 6.0, 8.0], SHELL);
        m.b([x - 4.2, 2.4, z - 4.2, 8.4, 1.4, 8.4], SEA);
        for i in steps(5) {
            let trunk = [x - 1.3 + i * 0.5, 6.0 + i * 4.2, z - 1.3, 2.6, 4.4, 2.6];
            m.b(trunk, pick([0x8a_6a42, 0x9a_7a4e], i));
        }
        m.b([x + 0.4, 25.4, z + 1.0, 2.0, 2.0, 2.0], 0x5a_3f2a);
        m.b([x + 2.0, 25.8, z - 2.0, 2.0, 2.0, 2.0], 0x5a_3f2a);
        for i in steps(5) {
            m.at([x + 1.2, 27.0, z], [i * 1.257 + 0.3, 0.0, 0.3], |m| {
                m.b([0.0, 0.0, -1.6, 7.0, 0.6, 3.2], 0x3f_9a52);
                m.at([7.0, 0.0, 0.0], [0.0, 0.0, -0.85], |m| {
                    m.tp([0.0, 0.0, -1.6, 7.0, 0.6, 3.2], 0x2f_8546, [1.0, 0.5]);
                });
            });
        }
    }

    /// Surfboards in a rack.
    fn books(&self, m: &mut Mason, x: f32, z: f32, seed: f32) {
        m.b([x + 2.0, 0.0, z + 1.0, 17.0, 3.0, 8.0], DRIFT);
        m.b([x + 2.0, 3.0, z + 1.0, 1.4, 18.0, 1.4], DRIFT);
        m.b([x + 17.6, 3.0, z + 1.0, 1.4, 18.0, 1.4], DRIFT);
        m.b([x + 2.0, 19.0, z + 1.0, 17.0, 1.4, 1.4], DRIFT);
        for k in steps(3) {
            let board = pick([SUN, CORAL, SEA], k + seed);
            m.at([x + 5.6 + k * 5.0, 3.0, z + 6.0], [0.0, -0.14, 0.0], |m| {
                m.b([-2.0, 0.0, -0.6, 4.0, 14.0, 1.2], board);
                m.tp([-2.0, 14.0, -0.6, 4.0, 11.0, 1.2], board, [0.2, 1.0]);
                m.b([-0.4, 1.0, 0.6, 0.8, 22.0, 0.12], WHITE);
            });
        }
    }

    /// A wicker sofa, a crate for a table and a parasol.
    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 62.0, 2.0, z + 20.0, 58.0, 5.0, 14.0], STRAW);
        for i in steps(3) {
            m.b([x + 61.8, 2.8 + i * 1.5, z + 34.0, 58.4, 0.5, 0.3], BAND);
        }
        m.b([x + 63.0, 7.0, z + 21.6, 56.0, 2.4, 12.0], WHITE);
        m.b([x + 62.0, 7.0, z + 20.0, 58.0, 9.0, 2.4], STRAW);
        m.tp(
            [x + 70.0, 16.0, z + 20.0, 42.0, 4.0, 2.4],
            STRAW,
            [0.6, 1.0],
        );
        for i in steps(3) {
            let pillow = pick([TURQ, 0xf0_7a6a, SUN], i);
            m.b([x + 67.0 + i * 17.0, 9.4, z + 22.6, 11.0, 6.0, 3.0], pillow);
        }
        m.b([x + 84.0, 0.0, z + 42.0, 14.0, 7.0, 10.0], DRIFT);
        for i in steps(3) {
            m.b(
                [x + 83.8, 1.4 + i * 2.2, z + 52.0, 14.4, 0.6, 0.3],
                0x8a_6a48,
            );
        }
        m.b([x + 87.0, 7.0, z + 44.0, 3.0, 2.6, 3.0], POST);
        m.b([x + 93.0, 7.0, z + 46.0, 3.0, 2.6, 3.0], POST);
        parasol(m, [x + 55.0, 0.0, z + 28.0], 33.0, 32.0, CORAL);
    }

    fn lounge_rug(&self) -> u32 {
        SUN
    }

    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), _side: f32) {
        for i in steps(9) {
            let board = [x, 0.0, -3.0 + i * 7.22, 3.0, 40.0, 6.9];
            m.b(board, pick([CREAM, upper, SHELL], i));
            let board = [x, 0.0, LOWER + i * 7.0, 3.0, 40.0, 6.7];
            m.b(board, pick([CREAM, lower, SHELL], i));
        }
        m.b([x - 0.6, 40.0, -3.4, 4.2, 2.0, 65.4], STRAW);
        m.b([x - 0.6, 40.0, LOWER - 0.4, 4.2, 2.0, 63.4], STRAW);
    }

    fn bench(&self, out: &mut Blocks, at: &Place) {
        super::today::bench(out, at, DRIFT, 0xd8_c39a);
    }

    fn in_the_way(&self, spot: &Spot, solid: &mut Vec<[f32; 4]>) {
        let (x, z) = (spot.x, spot.z);
        if spot.upper && spot.board.is_none() {
            solid.push([x + 78.0, z, x + 82.0, z + 10.0]);
            solid.push([x + 103.0, z, x + 107.0, z + 10.0]);
        }
        if spot.room.is_none() {
            solid.push([x + 84.0, z + 42.0, x + 98.0, z + 52.0]);
            solid.push([x + 54.5, z + 27.5, x + 55.5, z + 28.5]);
        }
    }
}
