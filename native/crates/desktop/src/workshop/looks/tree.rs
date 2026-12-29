//! Tree house: logs, rope nets, mushrooms and jars of fireflies, high on a trunk.

use super::mason::{pick, steps, Mason};
use super::{Front, Glow, Lamp, Lights, Roof, Style, Wall, DEPTH, LOWER};
use crate::workshop::blocks::{chance, mix, Blocks, Place};
use crate::workshop::building::Spot;
use crate::workshop::choice::Scenery;
use crate::workshop::math::V3;

const BARK: u32 = 0x6b_4c33;
const BARK2: u32 = 0x7e_5c3c;
const PLANK: u32 = 0x9a_7650;
const SLICE: u32 = 0xc9_a05a;
const LEAF: u32 = 0x5f_9a4a;
const LEAF2: u32 = 0x4a_8540;
const MOSS: u32 = 0x6f_9a4a;
const ROPE: u32 = 0xcb_b88a;
const TWIG: u32 = 0x8a_6a42;
const ROOT: u32 = 0x5e_4530;
const IRON: u32 = 0x3a_3d42;
const STALK: u32 = 0xf0_e6d0;
const CAP: u32 = 0xc8_443a;
const FLY: u32 = 0xf2_f08a;
const JAR: u32 = 0xdf_f5e0;
const WOOD: [u32; 7] = [BARK, BARK2, PLANK, SLICE, TWIG, ROOT, 0x7a_5a3c];

pub struct Tree;

/// What the trunk stands in: grass, or whatever lies round the building.
fn patch(round: Scenery) -> u32 {
    match round {
        Scenery::Snow => 0xdb_e3ee,
        Scenery::Desert => 0xcf_ae74,
        Scenery::Sea => 0x82_7d76,
        Scenery::None | Scenery::City | Scenery::Space => LEAF,
    }
}

/// A clump of leaves, `size` times as large.
fn clump(m: &mut Mason, [x, y, z]: V3, size: f32) {
    let parts = [
        ([-18.0, 0.0, -12.0, 30.0, 14.0, 26.0], LEAF2),
        ([-6.0, 8.0, -18.0, 32.0, 16.0, 30.0], LEAF),
        ([-24.0, 10.0, -2.0, 22.0, 12.0, 22.0], LEAF),
        ([4.0, 2.0, -4.0, 24.0, 13.0, 22.0], MOSS),
        ([-10.0, 20.0, -10.0, 22.0, 10.0, 20.0], MOSS),
    ];
    for ([a, u, c, w, h, d], color) in parts {
        let leaves = [
            x + a * size,
            y + u * size,
            z + c * size,
            w * size,
            h * size,
            d * size,
        ];
        m.b(leaves, color);
    }
}

/// The trees that lean over the building from behind.
fn trees(m: &mut Mason, wide: f32) {
    let trunk = |high: f32| [-4.0, 0.0, -4.0, 8.0, high, 8.0];
    m.at([-2.0, -8.0, -12.0], [0.0, -0.22, 0.22], |m| {
        m.b(trunk(74.0), BARK)
    });
    clump(m, [-22.0, 60.0, -34.0], 1.1);
    m.at([wide + 2.0, -8.0, -12.0], [0.0, -0.22, -0.22], |m| {
        m.b(trunk(78.0), BARK);
    });
    clump(m, [wide + 26.0, 64.0, -36.0], 1.2);
    let middle = wide / 2.0;
    m.at([middle - 10.0, -8.0, -14.0], [0.0, -0.3, 0.04], |m| {
        m.b(trunk(70.0), BARK);
    });
    clump(m, [middle - 6.0, 56.0, -42.0], 1.0);
}

fn window(m: &mut Mason, wx: f32, wall: &Wall) {
    for (along, up) in [(0.0, 15.0), (17.0, 15.0), (0.0, 29.0), (17.0, 29.0)] {
        m.b([wx + along, up, -3.0, 4.0, 4.0, 3.0], BARK);
    }
    m.all(&[
        ([wx - 1.0, 13.6, -0.3, 23.0, 1.4, 1.2], PLANK),
        ([wx - 1.0, 33.0, -0.3, 23.0, 1.4, 1.2], PLANK),
        ([wx - 1.0, 13.6, -0.3, 1.4, 20.8, 1.2], PLANK),
        ([wx + 20.6, 13.6, -0.3, 1.4, 20.8, 1.2], PLANK),
        ([wx + 10.0, 15.0, -1.6, 1.0, 18.0, 0.8], PLANK),
        ([wx, 23.5, -1.6, 21.0, 1.0, 0.8], PLANK),
    ]);
    if wall.open {
        return;
    }
    if wall.day {
        m.lit([wx, 15.0, -1.4, 21.0, 18.0, 0.2], 0xa9_d3ec);
        m.lit([wx, 15.0, -1.3, 7.0, 6.0, 0.3], 0x6f_ae5a);
        m.lit([wx + 15.0, 27.0, -1.3, 6.0, 6.0, 0.3], LEAF);
    } else {
        m.lit([wx, 15.0, -1.4, 21.0, 18.0, 0.2], 0x16_264a);
        m.lit([wx + 13.0, 25.0, -1.3, 4.0, 4.0, 0.3], 0xf7_ebc0);
        for (along, up) in [(3.0, 19.0), (7.0, 26.0), (16.0, 18.0)] {
            m.lit([wx + along, up, -1.2, 0.9, 0.9, 0.3], FLY);
        }
    }
}

/// A mushroom: its stalk, then its cap.
fn mushroom(m: &mut Mason, stalk: [f32; 6], cap: [f32; 6], color: u32) {
    m.tp(stalk, STALK, [0.8, 0.8]);
    m.tp(cap, color, [0.42, 0.42]);
}

impl Style for Tree {
    fn lamp(&self) -> u32 {
        0xe6_d98a
    }
    fn glow(&self) -> u32 {
        0xe6_f07a
    }
    fn ground(&self) -> f32 {
        -50.0
    }
    fn bed(&self) -> f32 {
        2.1
    }
    fn wall(&self, color: u32) -> u32 {
        mix(color, 0x5a_4030, 0.25)
    }
    fn lounge_wall(&self) -> u32 {
        MOSS
    }
    fn wood(&self) -> &'static [u32] {
        &WOOD
    }
    fn roof_colors(&self) -> Roof {
        Roof {
            ceiling: 0x4f_7f3f,
            rail: 0x5a_4030,
            beam: BARK,
            cord: ROPE,
            shade: TWIG,
            bulb: FLY,
        }
    }
    fn front_colors(&self) -> Front {
        Front {
            cap: BARK,
            end: BARK2,
            door: TWIG,
            knob: 0xd9_a441,
        }
    }

    fn base(&self, m: &mut Mason, wide: f32, round: Scenery) {
        m.b([-6.0, -4.0, -8.0, wide + 12.0, 4.0, 164.0], 0x7a_5a3c);
        m.b([-8.0, -5.5, -10.0, wide + 16.0, 5.0, 4.0], ROOT);
        m.b([-8.0, -5.5, 154.0, wide + 16.0, 5.0, 4.0], ROOT);
        let mut x = 30.0;
        while x + 10.0 < wide {
            m.b([x, -9.0, -6.0, 10.0, 5.0, 160.0], 0x5a_4030);
            x += 140.0;
        }
        let middle = wide / 2.0;
        m.tp(
            [middle - 48.0, -44.0, 24.0, 96.0, 36.0, 96.0],
            BARK,
            [0.7, 0.7],
        );
        for i in steps(4) {
            let (along, back) = (i % 2.0 * 84.0, (i / 2.0).floor() * 74.0);
            let root = [middle - 58.0 + along, -44.0, 20.0 + back, 32.0, 9.0, 30.0];
            m.tp(root, ROOT, [0.4, 0.4]);
        }
        let ground = [-30.0, -50.0, -30.0, wide + 60.0, 6.0, 216.0];
        m.tp(ground, patch(round), [0.95, 0.92]);
        trees(m, wide);
        m.b([wide + 7.0, -44.0, 68.0, 0.6, 40.0, 0.6], ROPE);
        m.b([wide + 7.0, -44.0, 80.0, 0.6, 40.0, 0.6], ROPE);
        for i in steps(8) {
            m.b([wide + 6.6, -40.0 + i * 4.8, 68.0, 1.2, 0.8, 12.6], PLANK);
        }
    }

    fn floor(&self, m: &mut Mason, x: f32, z: f32, wide: f32) {
        for r in steps(8) {
            let (mut at, mut k) = (x, 0.0);
            while at < x + wide {
                let long = 28.0 + chance(r * 7.1 + k * 3.3 + z + x) * 42.0;
                let long = long.min(x + wide - at);
                let shade = chance(r * 3.7 + k * 9.1 + z);
                let board = [at, 0.0, z + r * 7.75, long - 0.3, 0.3, 7.4];
                m.b(board, mix(PLANK, BARK2, shade));
                at += long.max(1.0);
                k += 1.0;
            }
        }
        m.b([x + 20.0, 0.3, z + 50.0, 9.0, 0.08, 6.0], MOSS);
        m.b([x + 140.0, 0.3, z + 30.0, 7.0, 0.08, 5.0], MOSS);
    }

    /// Slices of trunk to step on.
    fn corridor(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, 62.0, wide, 0.2, 24.0], 0x6b_5236);
        for i in steps((wide / 21.4).round() as u8) {
            for r in steps(2) {
                let turn = chance(i + r * 5.0) * 1.5;
                let slice = mix(0xb0_8a5a, PLANK, chance(i * 3.0 + r));
                let at = [11.0 + i * 21.4 + r * 10.0, 0.2, 68.0 + r * 12.0];
                m.at(at, [turn, 0.0, 0.0], |m| {
                    m.b([-5.0, 0.0, -5.0, 10.0, 0.5, 10.0], slice);
                    m.b([-3.0, 0.5, -3.0, 6.0, 0.08, 6.0], 0xc9_a56e);
                });
            }
        }
    }

    /// A barrel and a stump under a board.
    fn cart(&self, m: &mut Mason, x: f32) {
        m.all(&[
            ([x + 3.0, 0.0, 73.5, 11.0, 3.0, 8.0], BARK2),
            ([x + 2.0, 3.0, 73.0, 13.0, 5.0, 9.0], BARK2),
            ([x + 3.0, 8.0, 73.5, 11.0, 3.0, 8.0], BARK2),
            ([x + 1.8, 2.6, 72.8, 13.4, 0.6, 9.4], IRON),
            ([x + 1.8, 8.0, 72.8, 13.4, 0.6, 9.4], IRON),
        ]);
        m.tp([x + 17.0, 0.0, 74.0, 6.0, 11.0, 6.0], BARK, [0.8, 0.8]);
        m.all(&[
            ([x, 11.0, 72.0, 24.0, 1.2, 10.0], PLANK),
            ([x + 5.0, 12.2, 74.5, 6.0, 4.5, 6.0], IRON),
            ([x + 11.0, 14.0, 76.6, 2.4, 1.0, 1.0], IRON),
            ([x + 6.6, 16.7, 77.0, 2.8, 1.4, 1.0], IRON),
            ([x + 15.6, 12.2, 74.0, 2.6, 2.6, 2.6], TWIG),
            ([x + 19.6, 12.2, 76.0, 2.6, 2.6, 2.6], TWIG),
        ]);
    }

    /// A nest of twigs.
    fn cushion(&self, m: &mut Mason, x: f32, z: f32) {
        let twigs = [
            (-13.0, -8.0, 26.0, 3.4, 0.05),
            (-13.0, 4.0, 26.0, 3.4, -0.05),
            (-13.0, -5.0, 3.4, 10.0, 0.04),
            (9.6, -5.0, 3.4, 10.0, -0.04),
        ];
        for (along, back, wide, deep, turn) in twigs {
            m.at([x + along, 0.3, z + back], [turn, 0.0, 0.0], |m| {
                m.b([0.0, 0.0, 0.0, wide, 2.6, deep], 0x7a_5a3c);
            });
        }
        m.b([x - 9.6, 0.3, z - 5.0, 19.2, 2.0, 9.4], 0xd8_cdb0);
    }

    fn back(&self, m: &mut Mason, wall: &Wall) {
        let x = wall.x;
        for i in steps(26) {
            let px = x - 2.0 + i * 7.0;
            let wide = if i == 25.0 { 5.0 } else { 6.8 };
            let high = 37.0 + chance(i * 1.7 + x) * 6.0;
            let bark = mix(BARK, BARK2, chance(i + x * 0.3));
            if (12.0..=14.0).contains(&i) {
                m.b([px, 0.0, -3.0, wide, 15.0, 3.0], bark);
                m.b([px, 33.0, -3.0, wide, high - 33.0, 3.0], bark);
            } else {
                m.b([px, 0.0, -3.0, wide, high, 3.0], bark);
            }
            m.tp([px, high, -3.0, wide, 2.6, 3.0], wall.color, [0.35, 0.6]);
        }
        window(m, x + 82.0, wall);
        for i in steps(9) {
            let along = x + 8.0 + chance(i * 3.1 + x) * 30.0 + i % 3.0 * 4.0;
            let ivy = [along, 4.0 + i * 3.6, 0.05, 3.0 + chance(i) * 3.0, 2.4, 0.7];
            m.b(ivy, pick([LEAF2, LEAF], i));
        }
    }

    /// A bird house.
    fn art(&self, m: &mut Mason, x: f32) {
        m.b([x + 2.0, 17.0, 0.1, 8.0, 8.0, 5.0], SLICE);
        m.b([x + 4.6, 20.6, 5.1, 2.8, 2.8, 0.2], 0x2a_1c12);
        m.b([x + 5.6, 18.8, 5.1, 0.8, 0.8, 2.6], 0x7a_5a3c);
        m.at([x + 6.0, 26.4, 0.0], [0.0, 0.0, 0.62], |m| {
            m.b([-7.6, 0.0, -0.4, 8.0, 1.2, 6.6], 0xb8_443a);
        });
        m.at([x + 6.0, 26.4, 0.0], [0.0, 0.0, -0.62], |m| {
            m.b([-0.4, 0.0, -0.4, 8.0, 1.2, 6.6], 0xb8_443a);
        });
    }

    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        let posts = (long / 19.5).round();
        let gap = (long - 2.0) / posts;
        for i in steps(posts as u8 + 1) {
            let high = 8.8 + chance(i + from) * 1.2;
            m.b([from + i * gap, 0.0, 60.0, 2.0, high, 2.0], BARK);
        }
        for i in steps(posts as u8) {
            let x = from + i * gap + 1.0;
            let roll = (chance(i + from) - 0.5) * 0.06;
            m.at([x, 6.4, 60.5], [0.0, 0.0, roll], |m| {
                m.b([0.0, 0.0, 0.0, gap, 1.1, 1.0], TWIG);
            });
            let roll = (chance(i * 3.0 + from) - 0.5) * 0.07;
            m.at([x, 3.2, 60.6], [0.0, 0.0, roll], |m| {
                m.b([0.0, 0.0, 0.0, gap, 0.9, 0.8], TWIG);
            });
        }
        m.b([from + gap - 1.0, 8.6, 59.6, 4.0, 1.4, 3.0], LEAF);
    }

    /// Posts with a net of rope between them.
    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        let z = wall.z;
        for (from, wide) in [(wall.x - 2.0, 80.0), (wall.x + 102.0, 76.0)] {
            for p in steps(3) {
                let post = from + p * (wide - 2.4) / 2.0;
                m.b([post, 0.0, z - 2.2, 2.4, 38.0, 2.4], BARK);
            }
            m.b([from, 36.6, z - 2.0, wide, 1.8, 2.0], BARK2);
            m.b([from, 0.0, z - 2.0, wide, 4.0, 2.0], BARK2);
            m.b([from, 4.0, z - 1.8, wide, 3.4, 1.6], BARK);
            for k in steps((wide / 8.0).floor() as u8 - 1) {
                let rope = [from + (k + 1.0) * 8.0, 7.4, z - 1.2, 0.35, 29.2, 0.35];
                m.b(rope, ROPE);
            }
            for j in steps(4) {
                m.b([from, 10.0 + j * 7.3, z - 1.2, wide, 0.35, 0.35], ROPE);
            }
            m.b([from + 5.0, 25.6, z - 1.0, 10.0, 10.0, 0.3], wall.room);
            m.b([from + 4.6, 35.2, z - 1.1, 10.8, 0.6, 0.5], PLANK);
        }
    }

    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 3.0, 0.0, z, 2.0, 5.0, 62.0], BARK2);
        m.b([x - 3.3, 5.0, z, 2.6, 3.0, 62.0], BARK);
    }

    fn curb(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, DEPTH - 1.0, wide, 3.0, 2.4], BARK);
    }

    /// A rug of moss.
    fn rug(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        let dark = mix(rug, 0x3f_6a34, 0.4);
        m.all(&[
            ([x - 22.0, 0.3, z + 17.0, 44.0, 0.3, 38.0], dark),
            ([x - 28.0, 0.3, z + 23.0, 56.0, 0.3, 26.0], dark),
            ([x - 19.0, 0.5, z + 20.0, 38.0, 0.2, 32.0], rug),
            ([x - 25.0, 0.5, z + 26.0, 50.0, 0.2, 20.0], rug),
        ]);
        let line = mix(rug, 0xf4_ddb8, 0.4);
        m.b([x - 18.0, 0.72, z + 35.4, 36.0, 0.1, 1.2], line);
    }

    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, _rug: u32) {
        m.b([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], PLANK);
        if upper {
            m.b([x - 15.0, 24.0, z + 0.2, 2.0, 4.0, 3.0], BARK);
            m.b([x + 13.0, 24.0, z + 0.2, 2.0, 4.0, 3.0], BARK);
        } else {
            m.b([x - 17.6, 0.0, z + 1.4, 1.6, 28.0, 1.6], BARK);
            m.b([x + 16.0, 0.0, z + 1.4, 1.6, 28.0, 1.6], BARK);
            m.b([x + 17.6, 20.0, z + 1.6, 3.0, 1.0, 1.0], BARK);
            m.b([x + 19.6, 20.6, z + 1.0, 3.0, 1.6, 2.4], LEAF);
        }
    }

    /// A slab of trunk on two stumps, and a stump to sit on.
    fn desk(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        m.all(&[
            ([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], SLICE),
            ([x - 22.0, 9.0, z + 21.6, 44.0, 1.4, 0.6], BARK),
            ([x - 22.4, 9.0, z + 10.0, 0.6, 1.4, 12.0], BARK),
            ([x + 21.8, 9.0, z + 10.0, 0.6, 1.4, 12.0], BARK),
        ]);
        m.tp(
            [x - 20.0, 0.0, z + 11.0, 12.0, 9.0, 10.0],
            BARK2,
            [0.8, 0.8],
        );
        m.tp([x + 8.0, 0.0, z + 11.0, 12.0, 9.0, 10.0], BARK2, [0.8, 0.8]);
        m.b([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], 0xe9_e0c0);
        m.tp([x - 5.5, 0.0, z + 1.5, 11.0, 9.0, 8.0], BARK2, [0.86, 0.86]);
        m.b([x - 4.8, 9.0, z + 2.0, 9.6, 0.6, 7.0], mix(rug, LEAF, 0.35));
    }

    fn chair(&self, m: &mut Mason, x: f32, z: f32, cloth: u32) {
        m.all(&[
            ([x - 5.0, 9.4, z + 0.6, 1.0, 11.0, 1.0], TWIG),
            ([x - 0.5, 9.4, z + 0.6, 1.0, 12.4, 1.0], TWIG),
            ([x + 4.0, 9.4, z + 0.6, 1.0, 11.0, 1.0], TWIG),
            ([x - 5.6, 19.6, z + 0.5, 11.2, 1.2, 1.2], TWIG),
            ([x - 4.0, 12.0, z + 1.5, 8.0, 6.0, 0.5], cloth),
        ]);
    }

    fn things(&self, m: &mut Mason, x: f32, z: f32, _aisle: bool) {
        m.all(&[
            ([x - 12.4, 10.4, z + 12.4, 2.4, 2.8, 2.4], TWIG),
            ([x - 12.0, 12.6, z + 12.9, 0.4, 2.6, 0.4], 0xf2_c14e),
            ([x - 11.0, 12.6, z + 12.6, 0.4, 2.9, 0.4], 0x5f_c08f),
            ([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], 0x2c_3238),
            ([x - 13.4, 10.4, z + 17.4, 3.0, 0.3, 3.0], 0xff_d966),
            ([x + 12.0, 10.4, z + 12.2, 1.2, 2.0, 1.2], STALK),
        ]);
        m.tp([x + 10.8, 12.0, z + 11.0, 3.6, 1.8, 3.6], CAP, [0.4, 0.4]);
    }

    /// A jar; the fireflies in it are the light.
    fn lamp_stand(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 15.6, 10.4, z + 12.6, 4.8, 0.5, 4.8], BARK2);
        m.clear([x + 15.8, 10.9, z + 12.8, 4.4, 6.0, 4.4], JAR, 0.22);
        m.b([x + 16.0, 16.9, z + 13.0, 4.0, 0.9, 4.0], TWIG);
    }

    fn lamp_head(&self, out: &mut Blocks, x: f32, z: f32, on: bool) {
        if !on {
            return;
        }
        let here = &Place::HERE;
        out.lit(here, [x + 17.4, 12.4, z + 14.2, 1.2, 1.2, 1.2], FLY);
        out.lit(here, [x + 16.4, 14.2, z + 15.4, 0.7, 0.7, 0.7], FLY);
        out.lit(here, [x + 18.6, 13.4, z + 13.4, 0.7, 0.7, 0.7], 0xe6_f07a);
        out.lit(here, [x + 17.0, 15.4, z + 13.6, 0.6, 0.6, 0.6], FLY);
    }

    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x + 18.0, 14.0, z + 15.0]
    }

    /// Three mushrooms.
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        let stalk = [x - 2.2, 0.0, z - 2.2, 4.4, 13.0, 4.4];
        mushroom(m, stalk, [x - 6.5, 12.0, z - 6.5, 13.0, 6.0, 13.0], CAP);
        for (along, back) in [(-4.0_f32, -1.0), (2.4, 2.6), (-1.0, -4.6), (3.0, -3.0)] {
            let dot = [x + along, 14.0 + along.abs() * 0.1, z + back, 1.6, 1.4, 1.6];
            m.b(dot, 0xf4_efe2);
        }
        let stalk = [x + 3.0, 0.0, z + 2.0, 2.4, 6.0, 2.4];
        mushroom(m, stalk, [x + 0.8, 5.6, z - 0.2, 7.0, 3.4, 7.0], 0xd8_734a);
        let stalk = [x - 4.4, 0.0, z + 3.0, 1.6, 3.0, 1.6];
        mushroom(m, stalk, [x - 6.0, 2.8, z + 1.4, 4.8, 2.4, 4.8], CAP);
    }

    /// Books in a hollow trunk, with a jar among them.
    fn books(&self, m: &mut Mason, x: f32, z: f32, seed: f32) {
        const SPINES: [u32; 5] = [0xc7_583f, 0xd9_a441, 0x4c_8c86, 0x8a_6bb3, 0xd8_cdb8];
        m.b([x + 2.0, 0.0, z + 1.0, 17.0, 31.0, 1.6], 0x4a_3424);
        m.b([x + 2.0, 0.0, z + 1.0, 2.6, 31.0, 8.0], BARK);
        m.b([x + 16.4, 0.0, z + 1.0, 2.6, 31.0, 8.0], BARK);
        for s in steps(4) {
            m.b([x + 2.0, s * 9.6, z + 1.0, 17.0, 2.0, 8.0], BARK2);
            for k in steps(if s < 3.0 { 4 } else { 0 }) {
                let high = 4.6 + chance(k + s * 7.0 + seed) * 2.0;
                let book = [x + 5.0 + k * 2.4, s * 9.6 + 2.0, z + 3.0, 2.1, high, 5.0];
                m.b(book, pick(SPINES, k * 2.0 + s + seed));
            }
        }
        m.tp([x + 1.0, 31.0, z + 0.5, 19.0, 5.0, 9.0], BARK, [0.6, 0.6]);
        m.b([x + 6.0, 35.0, z + 2.0, 9.0, 3.0, 6.0], LEAF);
        m.clear([x + 14.2, 21.2, z + 4.4, 2.2, 3.0, 2.2], JAR, 0.25);
        m.lit([x + 15.0, 22.0, z + 5.2, 0.7, 0.7, 0.7], FLY);
    }

    /// A log to sit on and a stump for a table.
    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        m.all(&[
            ([x + 62.0, 2.0, z + 22.0, 58.0, 6.0, 11.0], BARK2),
            ([x + 61.6, 3.0, z + 23.0, 0.5, 4.0, 9.0], SLICE),
            ([x + 119.9, 3.0, z + 23.0, 0.5, 4.0, 9.0], SLICE),
            ([x + 62.0, 8.0, z + 20.0, 58.0, 6.0, 4.0], BARK),
            ([x + 64.0, 0.0, z + 23.0, 6.0, 2.0, 9.0], BARK),
            ([x + 112.0, 0.0, z + 23.0, 6.0, 2.0, 9.0], BARK),
        ]);
        for i in steps(3) {
            m.b([x + 66.0 + i * 18.0, 8.0, z + 24.4, 13.0, 1.6, 8.0], MOSS);
        }
        m.tp(
            [x + 84.0, 0.0, z + 42.0, 14.0, 7.0, 11.0],
            BARK2,
            [0.85, 0.85],
        );
        m.b([x + 83.0, 7.0, z + 41.4, 16.0, 1.0, 12.2], SLICE);
        m.b([x + 86.0, 8.0, z + 44.0, 2.6, 2.6, 2.6], TWIG);
        m.clear([x + 92.6, 8.0, z + 45.0, 4.0, 5.0, 4.0], JAR, 0.22);
        m.lit([x + 94.0, 9.6, z + 46.4, 1.2, 1.2, 1.2], FLY);
        m.b([x + 92.8, 13.0, z + 45.2, 3.6, 0.8, 3.6], TWIG);
    }

    fn lounge_rug(&self) -> u32 {
        0x8a_a860
    }

    fn lounge_lights(&self, x: f32, z: f32, lights: &mut Lights) {
        lights.lamps.push(Lamp {
            at: [x + 94.0, 20.0, z + 46.0],
            color: 0xe6_d98a,
            bright: (0.1, 1.1),
            reach: 60.0,
        });
        lights.glows.push(Glow {
            at: [x + 94.6, 10.2, z + 47.0],
            size: 8.0,
            color: 0xe6_f07a,
            strength: (0.2, 0.6),
        });
    }

    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), _side: f32) {
        for i in steps(9) {
            let high = 36.0 + chance(i * 2.3 + x) * 6.0;
            let log = [x, 0.0, -3.0 + i * 7.22, 3.0, high, 6.9];
            m.b(log, mix(BARK, BARK2, chance(i + x)));
            m.tp(
                [x, high, -3.0 + i * 7.22, 3.0, 2.6, 6.9],
                upper,
                [0.6, 0.35],
            );
            let high = 36.0 + chance(i * 4.1 + x) * 6.0;
            let log = [x, 0.0, LOWER + i * 7.0, 3.0, high, 6.7];
            m.b(log, mix(BARK, BARK2, chance(i * 3.0 + x)));
            m.tp(
                [x, high, LOWER + i * 7.0, 3.0, 2.6, 6.7],
                lower,
                [0.6, 0.35],
            );
        }
    }

    fn bench(&self, out: &mut Blocks, at: &Place) {
        let stump = [-7.0, 0.0, 5.0, 14.0, 4.8, 7.0];
        out.narrowed(at, stump, BARK2, [0.92, 0.9, 0.0, 0.0]);
    }

    fn in_the_way(&self, spot: &Spot, solid: &mut Vec<[f32; 4]>) {
        if spot.room.is_none() {
            let (x, z) = (spot.x, spot.z);
            solid.push([x + 83.0, z + 41.0, x + 99.0, z + 54.0]);
        }
    }
}
