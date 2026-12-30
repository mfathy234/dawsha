//! White office: white walls without windows, a green carpet, flat panels of light, and desks behind low dividers
//! with an old terminal on each. The only look where people work.

use super::mason::{pick, steps, Mason};
use super::{Front, Roof, Style, Wall, DEPTH, LOWER, ROOM};
use crate::workshop::blocks::{mix, Blocks, Place};
use crate::workshop::math::V3;
use crate::workshop::sign::Sign;
use crate::workshop::Scenery;

const WHITE: u32 = 0xe4_e9e6;
const PALE: u32 = 0xf2_f4f1;
const SEAM: u32 = 0xcf_d6d2;
const SKIRT: u32 = 0xa9_bab3;
const CARPET: [u32; 2] = [0x0a_503d, 0x0a_4c3a];
const TEAL: u32 = 0x0b_6059;
const DEEP: u32 = 0x08_5a54;
const CASE: u32 = 0xe6_e4da;
const DARK: u32 = 0x1b_2422;
const STEEL: u32 = 0x9a_a5a0;
const LEAF: u32 = 0x1f_8a5a;
/// How high a divider stands: over a desk, under the eyes of whoever sits behind it.
const DIVIDER: f32 = 15.5;
/// How wide the sign on the wall is, and how large one dot of the name under it.
const SIGN: f32 = 20.0;
const DOT: f32 = 0.45;

pub struct Office;

/// Thin lines down a wall, where its panels meet.
fn seams(m: &mut Mason, x: f32) {
    for i in steps(5) {
        m.b([x + 28.0 + i * 30.3, 1.6, 0.0, 0.25, 38.4, 0.2], SEAM);
    }
}

/// A board with a few sheets pinned to it.
fn board(m: &mut Mason, x: f32) {
    m.all(&[
        ([x, 17.0, -0.1, 14.0, 10.0, 0.6], 0xa9_cfc4),
        ([x + 1.4, 18.6, 0.5, 3.0, 4.0, 0.2], PALE),
        ([x + 5.4, 21.0, 0.5, 3.4, 4.4, 0.2], PALE),
        ([x + 9.8, 18.2, 0.5, 2.8, 3.6, 0.2], PALE),
        ([x + 9.6, 23.2, 0.5, 3.0, 2.6, 0.2], 0xf2_e7a8),
    ]);
}

/// The drawers under a desk, with the handles to whoever sits at it.
fn drawers(m: &mut Mason, x: f32, z: f32) {
    m.b([x + 11.0, 0.6, z + 10.6, 9.6, 8.4, 10.8], PALE);
    for i in steps(3) {
        m.b([x + 11.4, 1.0 + i * 2.75, z + 10.4, 8.8, 2.4, 0.3], WHITE);
        m.b([x + 14.0, 2.0 + i * 2.75, z + 10.2, 3.6, 0.4, 0.3], STEEL);
    }
}

/// The panels of light in one ceiling, and the lines of the grid they lie in.
fn panels(m: &mut Mason, wide: f32, day: bool) {
    let columns = (wide / 45.5).round().max(1.0);
    let mut at = 0.0;
    while at < columns {
        let x = (at + 0.5) * wide / columns;
        for (row, z) in [16.0, 44.0, LOWER + 16.0, LOWER + 44.0]
            .into_iter()
            .enumerate()
        {
            let on = day || (at as usize + row) % 5 == 0;
            let color = if on { 0xf6_fffa } else { 0x26_3331 };
            m.lit([x - 11.0, 41.0, z - 6.0, 22.0, 0.4, 12.0], color);
        }
        m.ceil([x - 22.9, 41.1, -3.0, 0.5, 0.4, DEPTH + 6.0], SEAM);
        at += 1.0;
    }
    for z in [2.0, 30.0, 58.0, LOWER + 2.0, LOWER + 30.0, LOWER + 58.0] {
        m.ceil([-3.0, 41.1, z, wide + 6.0, 0.4, 0.5], SEAM);
    }
}

impl Style for Office {
    fn people(&self) -> bool {
        true
    }
    fn daylight(&self) -> [(u32, f32); 3] {
        [(0xf4_faf6, 0.92), (0xd3_e6dc, 0.86), (0xff_ffff, 0.22)]
    }
    fn lamp(&self) -> u32 {
        0x9c_b9ad
    }
    fn glow(&self) -> u32 {
        0x5c_957f
    }
    fn wall(&self, color: u32) -> u32 {
        mix(WHITE, color, 0.05)
    }
    fn lounge_wall(&self) -> u32 {
        WHITE
    }
    fn wood(&self) -> &'static [u32] {
        &[]
    }
    fn roof_colors(&self) -> Roof {
        Roof {
            ceiling: 0xee_f1ee,
            rail: SEAM,
            beam: SEAM,
            cord: SEAM,
            shade: PALE,
            bulb: 0xf6_fffa,
        }
    }
    fn front_colors(&self) -> Front {
        Front {
            cap: SEAM,
            end: WHITE,
            door: 0xd3_dad6,
            knob: TEAL,
        }
    }
    /// A slab of pale stone with a dark foot, where other looks lie on earth.
    fn base(&self, m: &mut Mason, wide: f32, _round: Scenery) {
        m.all(&[
            ([-3.0, -4.0, -3.0, wide + 6.0, 4.0, DEPTH + 6.0], SEAM),
            ([-3.0, -9.0, -3.0, wide + 6.0, 5.0, DEPTH + 6.0], 0x33_403c),
        ]);
    }
    fn trim(&self) -> u32 {
        STEEL
    }
    fn plate(&self) -> u32 {
        DARK
    }
    fn floor(&self, m: &mut Mason, x: f32, z: f32, wide: f32) {
        for row in steps(3) {
            let mut from = 0.0;
            while from < wide {
                let color = pick(CARPET, row + (from / 30.0).round());
                let tile = [
                    x + from,
                    0.0,
                    z + row * 20.7,
                    (wide - from).min(30.0),
                    0.3,
                    20.7,
                ];
                m.b(tile, color);
                from += 30.0;
            }
        }
    }
    fn corridor(&self, m: &mut Mason, wide: f32) {
        let tiles = (wide / 22.75).round();
        let mut at = 0.0;
        while at < tiles {
            let x = at * 22.75;
            m.b([x, 0.0, 62.0, 22.5, 0.3, 11.8], pick([PALE, WHITE], at));
            m.b([x, 0.0, 74.0, 22.5, 0.3, 11.8], pick([WHITE, PALE], at));
            at += 1.0;
        }
    }
    fn cart(&self, m: &mut Mason, x: f32) {
        m.all(&[
            ([x, 9.6, 72.0, 24.0, 0.8, 10.0], PALE),
            ([x + 0.6, 0.6, 72.6, 22.8, 9.0, 8.8], WHITE),
            ([x, 0.0, 72.4, 24.0, 0.6, 9.2], DARK),
            ([x + 4.0, 5.6, 72.4, 5.0, 0.4, 0.3], STEEL),
            ([x + 15.0, 5.6, 72.4, 5.0, 0.4, 0.3], STEEL),
            ([x + 4.0, 10.4, 74.0, 6.0, 6.4, 6.0], PALE),
            ([x + 5.0, 14.6, 73.8, 4.0, 1.4, 0.3], DARK),
            ([x + 5.6, 10.4, 72.8, 2.8, 0.3, 1.4], STEEL),
            ([x + 13.0, 10.4, 75.0, 8.0, 0.3, 5.0], 0xa9_cfc4),
        ]);
    }
    fn back(&self, m: &mut Mason, wall: &Wall) {
        let x = wall.x;
        m.b([x - 2.0, 0.0, -3.0, ROOM, 40.0, 3.0], wall.color);
        m.b([x - 2.0, 0.0, -0.2, ROOM, 1.6, 0.5], SKIRT);
        seams(m, x);
    }
    fn art(&self, m: &mut Mason, x: f32) {
        board(m, x);
    }
    fn sign_depth(&self) -> f32 {
        0.4
    }
    fn sign(&self, m: &mut Mason, sign: &Sign, name: &str, x: f32, day: bool) {
        let left = x + 91.0 - SIGN / 2.0;
        sign.large(m, [left, 16.0, 0.3], SIGN, day);
        Sign::name(m, name, [x + 91.0, 11.2, 0.3], DOT, DEEP);
    }
    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        m.b([from, 0.0, 60.0, long, 8.0, 2.0], WHITE);
        m.b([from, 8.0, 59.8, long, 0.6, 2.4], TEAL);
    }
    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        let (x, z) = (wall.x, wall.z);
        for (from, wide) in [(x - 2.0, 80.0), (x + 102.0, 76.0)] {
            m.all(&[
                ([from, 0.0, z - 2.0, wide, 9.0, 2.0], wall.color),
                ([from, 9.0, z - 2.2, wide, 0.6, 2.4], TEAL),
                ([from, 37.0, z - 1.8, wide, 1.2, 1.6], SEAM),
            ]);
            for post in steps(3) {
                let along = from + post * wide / 2.0 - 0.6;
                m.b([along, 9.6, z - 1.6, 1.2, 27.4, 1.2], SEAM);
            }
            m.clear([from, 9.6, z - 1.3, wide, 27.4, 0.6], 0xdf_f3ee, 0.08);
        }
    }
    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 3.0, 0.0, z, 2.0, 9.0, 62.0], WHITE);
        m.b([x - 3.2, 9.0, z, 2.4, 0.6, 62.0], TEAL);
    }
    fn curb(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, DEPTH - 1.0, wide, 3.0, 2.0], WHITE);
        m.b([0.0, 3.0, DEPTH - 1.2, wide, 0.6, 2.4], SEAM);
    }
    fn rug(&self, _m: &mut Mason, _x: f32, _z: f32, _rug: u32) {}
    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, _rug: u32) {
        let (from, high) = if upper { (24.0, 4.0) } else { (0.0, 28.0) };
        m.all(&[
            ([x - 18.0, 28.0, z + 1.0, 36.0, 1.0, 6.0], PALE),
            ([x - 17.0, from, z + 1.2, 0.8, high, 1.0], SEAM),
            ([x + 16.2, from, z + 1.2, 0.8, high, 1.0], SEAM),
        ]);
    }
    fn desk(&self, m: &mut Mason, x: f32, z: f32, _rug: u32) {
        m.all(&[
            ([x - 22.0, 9.4, z + 10.0, 44.0, 1.0, 12.0], PALE),
            ([x - 22.0, 0.3, z + 10.4, 1.0, 9.1, 11.2], WHITE),
            ([x + 21.0, 0.3, z + 10.4, 1.0, 9.1, 11.2], WHITE),
            ([x - 23.4, 0.3, z + 22.0, 46.8, DIVIDER, 1.4], TEAL),
            ([x - 23.6, DIVIDER + 0.3, z + 21.8, 47.2, 0.6, 1.8], PALE),
            ([x - 24.6, 0.3, z + 10.0, 1.2, DIVIDER, 13.4], TEAL),
            ([x + 23.4, 0.3, z + 10.0, 1.2, DIVIDER, 13.4], TEAL),
        ]);
        drawers(m, x, z);
    }
    fn chair(&self, _m: &mut Mason, _x: f32, _z: f32, _cloth: u32) {}
    /// The terminal without its picture, and a tray of paper.
    fn things(&self, m: &mut Mason, x: f32, z: f32, _aisle: bool) {
        m.all(&[
            ([x - 4.0, 10.4, z + 15.4, 8.0, 0.8, 5.0], CASE),
            ([x - 5.2, 11.2, z + 14.6, 10.4, 7.6, 6.6], CASE),
            ([x - 4.4, 12.0, z + 14.4, 8.8, 6.0, 0.3], DARK),
            ([x - 3.6, 12.2, z + 21.2, 7.2, 5.2, 1.4], 0xd6_d4ca),
            ([x - 2.8, 16.2, z + 22.4, 5.6, 0.4, 0.3], STEEL),
            ([x - 2.8, 15.2, z + 22.4, 5.6, 0.4, 0.3], STEEL),
            ([x - 5.0, 10.4, z + 10.7, 10.0, 0.5, 2.8], CASE),
            ([x - 4.6, 10.9, z + 11.0, 9.2, 0.15, 2.2], PALE),
            ([x - 18.0, 10.4, z + 13.0, 6.4, 0.9, 7.6], DARK),
            ([x - 17.6, 10.9, z + 13.4, 5.6, 0.6, 6.8], PALE),
        ]);
    }
    fn lamp_stand(&self, _m: &mut Mason, _x: f32, _z: f32) {}
    fn lamp_head(&self, _out: &mut Blocks, _x: f32, _z: f32, _on: bool) {}
    /// The light of a terminal that is on comes from its screen.
    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x, 15.0, z + 12.0]
    }
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 4.0, 0.0, z - 4.0, 8.0, 6.0, 8.0], PALE);
        m.b([x - 3.4, 6.0, z - 3.4, 6.8, 0.4, 6.8], 0x3a_3f3c);
        for (i, (a, c, high)) in [
            (-2.6, -1.0, 15.0),
            (0.4, -2.4, 19.0),
            (-0.8, 1.0, 12.0),
            (2.0, 0.6, 16.0),
        ]
        .into_iter()
        .enumerate()
        {
            let color = pick([LEAF, 0x17_7a4f], i as f32);
            m.tp(
                [x + a - 1.3, 6.4, z + c - 1.3, 2.6, high, 2.6],
                color,
                [0.12, 0.12],
            );
        }
    }
    /// A cabinet of files where other looks have books.
    fn books(&self, m: &mut Mason, x: f32, z: f32, _seed: f32) {
        m.b([x + 2.0, 0.0, z + 1.0, 17.0, 22.0, 8.0], PALE);
        for i in steps(4) {
            m.b([x + 2.6, 0.8 + i * 5.3, z + 9.0, 15.8, 4.7, 0.3], WHITE);
            m.b([x + 8.0, 3.6 + i * 5.3, z + 9.3, 5.0, 0.5, 0.3], STEEL);
        }
    }
    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        m.all(&[
            ([x + 62.0, 0.0, z + 20.0, 58.0, 6.0, 14.0], PALE),
            ([x + 62.0, 6.0, z + 20.0, 58.0, 1.2, 14.0], TEAL),
            ([x + 62.0, 7.2, z + 20.0, 58.0, 7.0, 3.0], TEAL),
            ([x + 60.0, 0.0, z + 20.0, 2.0, 11.0, 15.0], PALE),
            ([x + 120.0, 0.0, z + 20.0, 2.0, 11.0, 15.0], PALE),
        ]);
    }
    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), _side: f32) {
        m.all(&[
            ([x, 0.0, -3.0, 3.0, 40.0, 65.0], upper),
            ([x - 0.2, 40.0, -3.4, 3.4, 1.4, 65.4], SEAM),
            ([x, 0.0, LOWER, 3.0, 40.0, 63.0], lower),
            ([x - 0.2, 40.0, LOWER - 0.4, 3.4, 1.4, 63.4], SEAM),
        ]);
    }
    fn roof(&self, m: &mut Mason, wide: f32, day: bool, open: bool) {
        let across = wide + 6.0;
        for (z, deep) in [(-3.0, 65.0), (LOWER, DEPTH + 3.0 - LOWER)] {
            m.ceil([-3.0, 41.4, z, across, 1.0, deep], 0xee_f1ee);
        }
        let light = [-3.0, 42.0, 62.0, across, 0.4, 24.0];
        if open {
            m.clear(light, 0xdf_f3ee, 0.08);
        } else {
            m.lit(light, if day { 0xf6_fffa } else { 0x1c_2a2a });
        }
        panels(m, wide, day);
    }
    /// The high table helpers stand at. Its middle is where the crate of other looks is.
    fn bench(&self, out: &mut Blocks, at: &Place) {
        out.solid(at, [-6.0, 11.4, 2.5, 12.0, 0.7, 12.0], PALE);
        out.solid(at, [-0.6, 0.5, 7.9, 1.2, 10.9, 1.2], STEEL);
        out.solid(at, [-3.6, 0.0, 4.9, 7.2, 0.5, 7.2], DARK);
    }
}
