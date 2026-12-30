//! Night market: stalls of corrugated iron, striped awnings, crates and paper lanterns.

use super::mason::{pick, steps, Mason};
use super::{Front, Glow, Lamp, Lights, Roof, Style, Wall, DEPTH, LOWER, ROOM};
use crate::workshop::blocks::{chance, mix, Blocks, Place};
use crate::workshop::building::Spot;
use crate::workshop::math::V3;

const CREAM: u32 = 0xf4_efe2;
const IRON: u32 = 0x2b_2d33;
const WIRE: u32 = 0x15_161a;
const POST: u32 = 0x5a_4636;
const WOOD: [u32; 8] = [
    0x8a_6a48, 0x7a_5a3c, 0x9a_7650, POST, 0x9a_6b42, 0x7b_5232, 0x8f_6340, 0x6e_5338,
];

pub struct Market;

fn window(m: &mut Mason, x: f32, wall: &Wall) {
    let steel = 0x8b_9198;
    m.all(&[
        ([x - 1.4, 12.6, -0.4, 28.8, 1.4, 1.6], steel),
        ([x - 1.4, 34.0, -0.4, 28.8, 1.4, 1.6], steel),
        ([x - 1.4, 12.6, -0.4, 1.4, 22.8, 1.6], steel),
        ([x + 26.0, 12.6, -0.4, 1.4, 22.8, 1.6], steel),
        ([x - 3.0, 12.4, -0.2, 32.0, 1.0, 4.6], 0xc9_ced3),
    ]);
    let stripe = mix(wall.room, 0xff_ffff, 0.1);
    let awning = |m: &mut Mason| {
        for i in steps(8) {
            m.b(
                [i * 4.0, 0.0, 0.0, 4.0, 0.7, 10.0],
                pick([stripe, CREAM], i),
            );
        }
    };
    if !wall.board {
        m.at([x - 3.0, 36.6, 0.6], [0.0, 0.5, 0.0], awning);
    }
    if wall.open {
        return;
    }
    if wall.day {
        m.lit([x, 14.0, -0.1, 26.0, 20.0, 0.2], 0x9e_c7e0);
        m.lit([x, 14.0, 0.0, 26.0, 6.0, 0.3], 0x6f_7f95);
        m.lit([x + 15.0, 20.0, 0.0, 7.0, 6.0, 0.3], 0x7f_8fa5);
    } else {
        m.lit([x, 14.0, -0.1, 26.0, 20.0, 0.2], 0x14_1a33);
        m.lit([x, 14.0, 0.0, 26.0, 7.0, 0.3], 0x1f_2540);
        m.lit([x + 15.0, 21.0, 0.0, 7.0, 7.0, 0.3], 0x1f_2540);
        for (along, up) in [
            (3.0, 17.0),
            (8.0, 16.0),
            (17.0, 23.0),
            (20.0, 19.0),
            (12.0, 17.0),
        ] {
            m.lit([x + along, up, 0.1, 1.4, 1.4, 0.3], 0xff_d27a);
        }
    }
}

/// The table and the stools before the bench, and the lanterns over it.
fn lounge_table(m: &mut Mason, x: f32, z: f32) {
    m.b([x + 78.0, 7.0, z + 40.0, 26.0, 1.2, 12.0], 0x9a_6b42);
    for px in [x + 79.0, x + 101.6] {
        for pz in [z + 41.0, z + 49.4] {
            m.b([px, 0.0, pz, 1.4, 7.0, 1.4], POST);
        }
    }
    for i in steps(3) {
        let turned = [0.0, 0.0, std::f32::consts::PI];
        m.at([x + 84.0 + i * 7.0, 8.2, z + 46.0], turned, |m| {
            m.tp([-2.0, -2.2, -2.0, 4.0, 2.2, 4.0], 0xf4_f1ea, [0.6, 0.6]);
        });
    }
    m.b([x + 98.0, 8.2, z + 42.0, 3.4, 3.0, 3.4], 0x3a_3d42);
    m.tp(
        [x + 68.0, 0.0, z + 42.0, 8.0, 7.0, 8.0],
        0x3f_6fb0,
        [0.75, 0.75],
    );
    m.tp(
        [x + 106.0, 0.0, z + 43.0, 8.0, 7.0, 8.0],
        0xd9_4f3d,
        [0.75, 0.75],
    );
    m.b([x + 57.0, 0.0, z + 17.0, 1.4, 34.0, 1.4], IRON);
    m.b([x + 124.0, 0.0, z + 17.0, 1.4, 34.0, 1.4], IRON);
    m.b([x + 57.0, 33.0, z + 17.5, 68.0, 0.3, 0.3], WIRE);
    for i in steps(5) {
        let px = x + 64.0 + i * 13.4;
        let paper = [0xff_6a4a, 0xff_b04a, 0xff_6a4a, 0xff_d27a, 0xff_6a4a];
        m.b([px + 1.3, 30.2, z + 17.5, 0.3, 2.8, 0.3], WIRE);
        m.lit([px, 26.0, z + 16.0, 3.0, 4.2, 3.0], pick(paper, i));
        m.b([px + 0.6, 25.5, z + 16.6, 1.8, 0.5, 1.8], IRON);
    }
}

/// The produce on the three steps of a stall.
fn produce(m: &mut Mason, x: f32, z: f32) {
    for i in steps(8) {
        let row = (i / 4.0).floor();
        let at = [
            x + 3.2 + (i % 4.0) * 4.0,
            8.0,
            z + 6.5 + row * 1.2,
            3.0,
            2.0,
            1.1,
        ];
        m.b(at, pick([0xf0_8a2a, 0xe8_c14a], row));
    }
    for i in steps(4) {
        let at = [x + 3.4 + i * 3.9, 16.0, z + 4.3, 3.0, 2.4, 1.6];
        m.b(at, pick([0xc8_443a, 0x7f_ae4a], i));
    }
    for i in steps(3) {
        let at = [x + 4.0 + i * 5.0, 24.0, z + 1.6, 3.0, 3.4, 2.0];
        m.b(at, pick([0x9f_d0c8, 0xe8_d9a0, 0xc8_9ad0], i));
    }
}

impl Style for Market {
    fn lamp(&self) -> u32 {
        0xff_8f5a
    }
    fn glow(&self) -> u32 {
        0xff_7a4a
    }
    fn bed(&self) -> f32 {
        5.1
    }
    fn wall(&self, color: u32) -> u32 {
        mix(color, 0x20_222b, 0.45)
    }
    fn lounge_wall(&self) -> u32 {
        0x3d_5a48
    }
    fn wood(&self) -> &'static [u32] {
        &WOOD
    }
    fn roof_colors(&self) -> Roof {
        Roof {
            ceiling: 0x34_373f,
            rail: 0x23_252b,
            beam: 0x4a_4e57,
            cord: 0x1a_1a1a,
            shade: 0xb8_343a,
            bulb: 0xff_b07a,
        }
    }
    fn front_colors(&self) -> Front {
        Front {
            cap: 0x23_252b,
            end: 0x3a_3d46,
            door: 0x7a_2f2a,
            knob: 0xd8_b24a,
        }
    }

    fn base(&self, m: &mut Mason, wide: f32, _round: crate::workshop::Scenery) {
        m.b([-6.0, -9.0, -8.0, wide + 12.0, 7.0, 164.0], 0x1f_2228);
        m.b([-4.0, -2.0, -6.0, wide + 8.0, 2.0, 160.0], 0x3a_3d46);
    }

    fn floor(&self, m: &mut Mason, x: f32, z: f32, _wide: f32) {
        for i in steps(12) {
            for r in steps(4) {
                let shade = chance(i * 7.3 + r * 3.1 + x + z);
                let stone = [x + i * 15.0, 0.0, z + r * 15.5, 14.6, 0.3, 15.1];
                m.b(stone, mix(0x5a_5e68, 0x4a_4e57, shade));
            }
        }
    }

    fn corridor(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, 62.0, wide, 0.25, 24.0], 0x30_333b);
        let mut x = 4.0;
        while x + 8.0 <= wide {
            m.b([x, 0.25, 73.2, 12.0, 0.1, 1.6], 0xd8_b24a);
            x += 22.0;
        }
    }

    fn cart(&self, m: &mut Mason, x: f32) {
        m.b([x + 1.0, 3.0, 73.0, 22.0, 7.0, 8.0], 0xb8_443a);
        m.b([x, 10.0, 72.0, 24.0, 1.2, 10.0], 0xc9_ced3);
        m.wheel([x + 5.0, 3.0, 81.0], 3.0, 0x1f_1f22);
        m.wheel([x + 19.0, 3.0, 81.0], 3.0, 0x1f_1f22);
        for (px, pz) in [(0.4, 72.4), (22.8, 72.4), (0.4, 80.8), (22.8, 80.8)] {
            m.b([x + px, 11.2, pz, 0.8, 15.0, 0.8], IRON);
        }
        for i in steps(7) {
            let stripe = pick([0xb8_343a, CREAM], i);
            m.b([x - 2.0 + i * 4.0, 26.0, 70.0, 4.0, 1.0, 14.0], stripe);
        }
        m.b([x + 4.0, 11.2, 74.0, 7.0, 4.6, 6.0], 0x3a_3d42);
        m.lit([x + 4.6, 15.8, 74.6, 5.8, 0.2, 4.8], 0xff_d28a);
        m.b([x + 14.0, 11.2, 74.5, 3.4, 1.6, 3.4], CREAM);
        m.b([x + 18.4, 11.2, 76.5, 3.4, 1.6, 3.4], CREAM);
        m.lit([x + 23.4, 20.0, 81.6, 2.6, 3.6, 2.6], 0xff_6a4a);
        m.b([x + 24.4, 23.6, 82.6, 0.5, 2.4, 0.5], 0x1a_1a1a);
    }

    fn cushion(&self, m: &mut Mason, x: f32, z: f32) {
        let basket = [x - 11.0, 0.3, z - 7.0, 22.0, 5.0, 13.0];
        m.tp(basket, 0xb0_8a52, [1.12, 1.12]);
        m.b([x - 10.6, 4.4, z - 6.6, 21.2, 1.0, 12.2], 0xc8_5a4a);
    }

    fn back(&self, m: &mut Mason, wall: &Wall) {
        let (x, c) = (wall.x, wall.color);
        let wx = x + 78.0;
        let all = [x - 2.0, 0.0, -3.0, ROOM, 40.0, 3.0];
        m.holed(all, c, [wx, 14.0, 26.0, 20.0]);
        for i in steps(46) {
            let px = x - 2.0 + i * 4.0;
            if px < wx - 3.0 || px > wx + 27.0 {
                m.b([px, 3.0, -0.1, 2.0, 34.0, 0.6], mix(c, 0xff_ffff, 0.09));
            }
        }
        m.b([x - 2.0, 0.0, -0.2, ROOM, 3.0, 0.9], IRON);
        m.b([x - 2.0, 37.0, -0.4, ROOM, 4.4, 2.4], mix(c, 0, 0.35));
        window(m, wx, wall);
        m.b([x + 2.0, 33.6, 0.9, ROOM - 8.0, 0.25, 0.25], WIRE);
        for i in steps(12) {
            if (x + 10.0 + i * 14.4 - wx - 13.0).abs() > 18.0 {
                let bulb = pick([0xff_d27a, 0xff_7a5a, 0x7f_d9c8, 0xff_b04a], i);
                m.lit([x + 9.0 + i * 14.4, 31.4, 0.4, 1.8, 2.0, 1.8], bulb);
            }
        }
    }

    fn art(&self, m: &mut Mason, x: f32) {
        let (pink, teal) = (0xff_6aa8, 0x5f_e0d0);
        m.b([x - 1.0, 16.0, -0.1, 14.0, 12.0, 0.6], 0x1c_1e26);
        m.lit([x, 17.0, 0.5, 12.0, 0.5, 0.3], pink);
        m.lit([x, 26.5, 0.5, 12.0, 0.5, 0.3], pink);
        m.lit([x, 17.0, 0.5, 0.5, 10.0, 0.3], pink);
        m.lit([x + 11.5, 17.0, 0.5, 0.5, 10.0, 0.3], pink);
        m.lit([x + 3.5, 19.0, 0.5, 5.0, 0.8, 0.3], teal);
        m.lit([x + 2.5, 19.8, 0.5, 7.0, 2.2, 0.3], teal);
        for (along, up) in [(4.0, 22.6), (5.0, 22.2)] {
            m.at([x + along, up, 0.5], [0.0, 0.0, 0.5], |m| {
                m.lit([0.0, 0.0, 0.0, 5.5, 0.4, 0.3], 0xff_d27a);
            });
        }
    }

    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        let posts = (long / 19.5).round();
        for i in steps(posts as u8 + 1) {
            let x = from + i * (long - 1.2) / posts;
            m.b([x, 0.0, 60.4, 1.2, 9.6, 1.2], POST);
        }
        m.b([from, 5.4, 60.6, long, 1.0, 0.8], 0x7a_5a3c);
        m.b([from, 2.4, 60.6, long, 1.0, 0.8], 0x7a_5a3c);
        m.b([from, 9.0, 60.9, long, 0.25, 0.25], WIRE);
        for i in steps((long / 5.2).floor() as u8) {
            let flag = pick([0xff_7a5a, 0xff_d27a, 0x7f_d9c8, CREAM], i);
            let down = [0.0, 0.0, std::f32::consts::PI];
            m.at([from + 3.0 + i * 5.2, 9.0, 61.0], down, |m| {
                m.tp([-1.6, 0.0, -0.15, 3.2, 3.4, 0.3], flag, [0.0, 1.0]);
            });
        }
    }

    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        let (x, z) = (wall.x, wall.z);
        let stripe = mix(wall.room, 0xff_ffff, 0.1);
        for (from, wide) in [(x - 2.0, 80.0), (x + 102.0, 76.0)] {
            m.b([from, 0.0, z - 2.0, wide, 8.0, 2.0], wall.color);
            m.b([from, 8.0, z - 2.6, wide, 1.0, 3.2], 0xc9_ced3);
            for p in steps(3) {
                let post = from + p * (wide - 1.2) / 2.0;
                m.b([post, 9.0, z - 1.6, 1.2, 28.0, 1.2], IRON);
            }
            m.b([from, 37.0, z - 1.8, wide, 1.4, 1.6], IRON);
            for i in steps((wide / 4.0).floor() as u8) {
                let flap = [from + i * 4.0, 32.4, z - 1.4, 4.0, 4.6, 0.5];
                m.b(flap, pick([stripe, CREAM], i));
            }
            for part in [0.25, 0.75] {
                let at = from + wide * part;
                m.b([at - 0.2, 28.4, z - 0.6, 0.4, 4.0, 0.4], WIRE);
                m.lit([at - 1.6, 24.4, z - 2.0, 3.2, 4.0, 3.2], 0xff_6a4a);
                m.b([at - 1.0, 23.8, z - 1.4, 2.0, 0.6, 2.0], IRON);
            }
        }
    }

    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        for k in steps(8) {
            let high = 5.0 + chance(k + x) * 3.6;
            let crate_ = [x - 3.4, 0.0, z + k * 7.75, 3.0, high, 7.2];
            m.b(crate_, pick([0x8a_6a48, 0x7a_5a3c, 0x9a_7650], k));
        }
    }

    fn curb(&self, m: &mut Mason, wide: f32) {
        let mut i = 0.0;
        while i * 13.0 < wide {
            let long = (wide - i * 13.0).min(13.0);
            let paint = pick([IRON, 0xd8_b24a], i);
            m.b([i * 13.0, 0.0, DEPTH - 1.0, long, 2.6, 2.0], paint);
            i += 1.0;
        }
    }

    fn rug(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        let pale = mix(rug, 0xf4_ddb8, 0.5);
        for i in steps(10) {
            let band = [x - 28.0, 0.3, z + 16.0 + i * 4.0, 56.0, 0.3, 3.8];
            m.b(band, pick([rug, pale], i));
        }
        for i in steps(14) {
            let at = z + 16.4 + i * 2.8;
            m.b([x - 30.0, 0.3, at, 2.0, 0.2, 1.6], pale);
            m.b([x + 28.0, 0.3, at, 2.0, 0.2, 1.6], pale);
        }
    }

    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, rug: u32) {
        m.b([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], 0x8a_6a48);
        if upper {
            m.b([x - 16.6, 29.2, z + 1.2, 0.4, 11.0, 0.4], 0x9a_a0a6);
            m.b([x + 16.2, 29.2, z + 1.2, 0.4, 11.0, 0.4], 0x9a_a0a6);
        } else {
            m.b([x - 18.4, 0.0, z + 1.0, 1.2, 43.0, 1.2], IRON);
            m.b([x + 17.2, 0.0, z + 1.0, 1.2, 43.0, 1.2], IRON);
        }
        let high = if upper { 42.6 } else { 43.0 };
        m.at([x - 20.0, high, z - 0.6], [0.0, 0.4, 0.0], |m| {
            for i in steps(8) {
                m.b([i * 5.0, 0.0, 0.0, 5.0, 0.6, 9.0], pick([rug, CREAM], i));
            }
        });
    }

    fn desk(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        m.b([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], 0x9a_6b42);
        m.b([x - 20.0, 2.6, z + 11.0, 40.0, 6.4, 10.0], 0x7b_5232);
        for i in steps(3) {
            m.b(
                [x - 20.2, 3.0 + i * 2.2, z + 21.0, 40.4, 1.2, 0.4],
                0x8f_6340,
            );
        }
        m.wheel([x - 13.0, 3.6, z + 21.6], 3.6, 0x25_262b);
        m.wheel([x + 13.0, 3.6, z + 21.6], 3.6, 0x25_262b);
        m.b([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], 0xf3_eadb);
        m.tp([x - 5.5, 0.0, z + 1.5, 11.0, 9.0, 8.0], rug, [0.72, 0.72]);
        let seat = mix(rug, 0xff_ffff, 0.2);
        m.b([x - 4.4, 9.0, z + 2.2, 8.8, 0.5, 6.6], seat);
    }

    fn chair(&self, _m: &mut Mason, _x: f32, _z: f32, _cloth: u32) {}

    fn things(&self, m: &mut Mason, x: f32, z: f32, aisle: bool) {
        m.all(&[
            ([x - 12.4, 10.4, z + 12.4, 2.4, 2.8, 2.4], 0x3f_6f8f),
            ([x - 12.0, 12.6, z + 12.9, 0.4, 2.6, 0.4], 0xf2_c14e),
            ([x - 11.2, 12.6, z + 13.4, 0.4, 2.1, 0.4], 0xe0_4b3c),
            ([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], 0x2c_3238),
            ([x - 13.4, 10.4, z + 17.4, 3.0, 0.3, 3.0], 0xff_d966),
            ([x + 11.0, 10.4, z + 12.0, 2.6, 2.2, 2.6], 0xe9_e2d0),
            ([x + 11.4, 12.2, z + 12.4, 1.8, 0.3, 1.8], 0x8a_4a2a),
        ]);
        // The handles and the crate of fruit would stand in the way in.
        if aisle {
            return;
        }
        m.b([x + 22.0, 7.4, z + 11.6, 8.0, 0.9, 0.9], POST);
        m.b([x + 22.0, 7.4, z + 19.6, 8.0, 0.9, 0.9], POST);
        m.b([x + 24.0, 0.0, z + 12.0, 10.0, 5.0, 8.0], 0x8a_6a48);
        for i in steps(6) {
            let fruit = if i == 4.0 { 0xe8_c14a } else { 0xf0_8a2a };
            let (along, back) = (i % 3.0 * 3.1, (i / 3.0).floor() * 3.4);
            m.b(
                [x + 24.6 + along, 5.0, z + 12.8 + back, 2.6, 2.2, 2.6],
                fruit,
            );
        }
    }

    fn lamp_stand(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 16.0, 10.4, z + 13.0, 4.0, 0.6, 4.0], IRON);
        m.b([x + 17.6, 11.0, z + 14.6, 0.8, 5.4, 0.8], POST);
        m.b([x + 16.4, 16.2, z + 13.4, 3.2, 0.6, 3.2], IRON);
        m.b([x + 16.4, 21.4, z + 13.4, 3.2, 0.6, 3.2], IRON);
    }

    fn lamp_head(&self, out: &mut Blocks, x: f32, z: f32, on: bool) {
        let paper = [x + 15.0, 16.8, z + 12.0, 6.0, 4.6, 6.0];
        if on {
            out.lit(&Place::HERE, paper, 0xff_8a5a);
        } else {
            out.solid(&Place::HERE, paper, 0x9a_4a3a);
        }
    }

    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x + 18.0, 19.0, z + 16.0]
    }

    /// Sugar cane in a tub.
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        m.tp(
            [x - 4.5, 0.0, z - 4.5, 9.0, 7.0, 9.0],
            0xe9_e6df,
            [0.8, 0.8],
        );
        m.b([x - 4.0, 2.6, z - 4.6, 8.0, 1.2, 9.2], 0x3f_6f9f);
        for i in steps(4) {
            let px = x - 2.6 + i % 2.0 * 3.4;
            let pz = z - 2.4 + (i / 2.0).floor() * 3.2;
            let high = 20.0 + chance(i + x) * 9.0;
            m.b(
                [px, 6.0, pz, 1.3, high, 1.3],
                pick([0x6f_aa52, 0x5f_9a4a], i),
            );
            for k in steps(3) {
                m.b(
                    [px - 0.2, 10.0 + k * 6.0, pz - 0.2, 1.7, 0.5, 1.7],
                    0x3f_7a3a,
                );
            }
            m.at([px + 0.6, high + 3.0, pz + 0.6], [i * 1.6, 0.0, 0.5], |m| {
                m.b([0.0, 0.0, -1.0, 6.0, 0.4, 2.0], 0x4f_9a45);
            });
            let lower = [i * 1.6 + 2.2, 0.0, 0.4];
            m.at([px + 0.6, high - 3.0, pz + 0.6], lower, |m| {
                m.b([0.0, 0.0, -1.0, 5.0, 0.4, 2.0], 0x62_ad52);
            });
        }
    }

    /// A stall of fruit in three steps under a sign.
    fn books(&self, m: &mut Mason, x: f32, z: f32, _seed: f32) {
        let (wood, dark) = (0x8a_6a48, 0x6e_5338);
        m.b([x + 2.0, 0.0, z + 1.0, 17.0, 8.0, 8.0], wood);
        m.b([x + 2.0, 8.0, z + 1.0, 17.0, 8.0, 5.4], wood);
        m.b([x + 2.0, 16.0, z + 1.0, 17.0, 8.0, 3.0], wood);
        for (y, back) in [
            (2.0, 9.0),
            (5.0, 9.0),
            (10.0, 6.4),
            (13.0, 6.4),
            (18.0, 4.0),
            (21.0, 4.0),
        ] {
            m.b([x + 1.8, y, z + back, 17.4, 1.0, 0.3], dark);
        }
        produce(m, x, z);
        m.b([x + 1.0, 28.4, z + 0.6, 19.0, 5.0, 1.0], 0x1c_1e26);
        m.lit([x + 3.0, 30.0, z + 1.6, 6.0, 0.8, 0.2], 0xff_d27a);
        m.lit([x + 3.0, 31.6, z + 1.6, 10.0, 0.8, 0.2], 0xff_6aa8);
        m.lit([x + 11.0, 30.0, z + 1.6, 5.0, 0.8, 0.2], 0x5f_e0d0);
    }

    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 62.0, 6.0, z + 22.0, 58.0, 1.6, 10.0], 0x8a_6a48);
        for px in [x + 64.0, x + 116.0] {
            for pz in [z + 23.0, z + 29.0] {
                m.b([px, 0.0, pz, 2.0, 6.0, 2.0], POST);
            }
        }
        m.b([x + 62.0, 3.0, z + 26.4, 58.0, 1.0, 1.0], POST);
        for i in steps(3) {
            let pad = pick([0xc8_443a, 0xe8_b84a, 0x3f_8f8a], i);
            m.b([x + 67.0 + i * 19.0, 7.6, z + 23.0, 12.0, 1.6, 8.0], pad);
        }
        lounge_table(m, x, z);
    }

    fn lounge_lights(&self, x: f32, z: f32, lights: &mut Lights) {
        lights.lamps.push(Lamp {
            at: [x + 91.0, 22.0, z + 26.0],
            color: 0xff_6a3a,
            bright: (0.14, 1.5),
            reach: 84.0,
        });
        for along in [65.5, 92.3, 119.1] {
            lights.glows.push(Glow {
                at: [x + along, 28.0, z + 17.5],
                size: 9.0,
                color: 0xff_7a4a,
                strength: (0.25, 0.7),
            });
        }
    }

    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), side: f32) {
        let inner = if side < 0.0 { x + 3.0 } else { x - 0.5 };
        m.b([x, 0.0, -3.0, 3.0, 40.0, 65.0], upper);
        m.b([x, 0.0, LOWER, 3.0, 40.0, 63.0], lower);
        m.b([x - 0.2, 40.0, -3.4, 3.4, 1.4, 65.4], 0x23_252b);
        m.b([x - 0.2, 40.0, LOWER - 0.4, 3.4, 1.4, 63.4], 0x23_252b);
        for i in steps(15) {
            let rib = [inner, 3.0, -1.0 + i * 4.2, 0.5, 34.0, 2.0];
            m.b(rib, mix(upper, 0xff_ffff, 0.09));
            let rib = [inner, 3.0, LOWER + 1.0 + i * 4.2, 0.5, 34.0, 2.0];
            m.b(rib, mix(lower, 0xff_ffff, 0.09));
        }
    }

    fn bench(&self, out: &mut Blocks, at: &Place) {
        super::today::bench(out, at, 0x2f_6fb0, 0x4f_8fd0);
        for i in steps(4) {
            let slot = [-6.0 + i * 3.3, 1.0, 12.0, 2.0, 2.2, 0.2];
            out.solid(at, slot, 0x1f_4f80);
        }
    }

    fn in_the_way(&self, spot: &Spot, solid: &mut Vec<[f32; 4]>) {
        let (x, z) = (spot.x, spot.z);
        if spot.room.is_some() {
            solid.push([x + 150.0, z, x + 162.0, z + 20.0]);
        } else {
            solid.push([x + 68.0, z + 40.0, x + 114.0, z + 52.0]);
            solid.push([x + 57.0, z + 17.0, x + 58.4, z + 18.4]);
            solid.push([x + 124.0, z + 17.0, x + 125.4, z + 18.4]);
        }
    }
}
