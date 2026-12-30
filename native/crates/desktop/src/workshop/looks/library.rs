//! Old library: walls of books, tall windows, brass and green lamps.

use super::mason::{pick, steps, Mason};
use super::{Front, Glow, Lamp, Lights, Roof, Style, Wall, DEPTH, LOWER, ROOM};
use crate::workshop::blocks::{chance, mix, Blocks, Place};
use crate::workshop::building::Spot;
use crate::workshop::math::V3;

const WAL: u32 = 0x4a_2f20;
const WAL2: u32 = 0x5a_3a26;
const WAL3: u32 = 0x6e_4a34;
const DARK: u32 = 0x3a_261a;
const BRASS: u32 = 0xc9_a24a;
const OX: u32 = 0x6a_2a2a;
const GREEN: u32 = 0x2a_4a3a;
const NAVY: u32 = 0x1f_2a44;
const PAPER: u32 = 0xe9_e0c8;
const PALE: u32 = 0xe6_dfd0;
const BLACK: u32 = 0x2b_2a2e;
const LEAD: u32 = 0x2f_2a26;
const BOOKS: [u32; 8] = [
    0x7a_2a2a, GREEN, 0x2a_3a5a, 0x8a_6a2a, 0x5a_2a4a, 0xc9_b89a, 0x3a_2a20, 0x8a_3a2a,
];
const WOOD: [u32; 6] = [WAL, WAL2, WAL3, DARK, 0x7a_5234, 0x6a_4428];

pub struct Library;

/// Shelves of books along a back wall, from `from` and `wide` long.
fn bookcase(m: &mut Mason, from: f32, wide: f32) {
    m.b([from, 0.0, -0.1, wide, 35.0, 0.5], DARK);
    for s in steps(5) {
        m.b([from, s * 8.6, 0.0, wide, 1.0, 3.6], WAL2);
    }
    let posts = (wide / 19.5).round();
    for i in steps(posts as u8 + 1) {
        let post = from + i * (wide - 1.2) / posts;
        m.b([post, 0.0, 0.0, 1.2, 35.4, 3.8], WAL2);
    }
    for s in steps(4) {
        let (mut at, mut k) = (from + 1.6, 0.0);
        while at < from + wide - 3.4 {
            let thick = 2.2 + chance(k * 1.3 + s * 7.0 + from) * 1.4;
            let odd = chance(k * 5.7 + s * 3.1 + from);
            if odd > 0.1 {
                let high = 4.6 + chance(k + s * 11.0 + from) * 2.6;
                let color = pick(BOOKS, k * 3.0 + s * 5.0 + (odd * 8.0).floor());
                m.b([at, s * 8.6 + 1.0, 0.4, thick - 0.15, high, 2.8], color);
            }
            at += thick;
            k += 1.0;
        }
    }
}

/// The tall window of a back wall, in its case of wood.
fn window(m: &mut Mason, wx: f32, wall: &Wall) {
    m.all(&[
        ([wx - 3.4, 0.0, -0.2, 3.0, 39.0, 4.2], WAL3),
        ([wx + 20.4, 0.0, -0.2, 3.0, 39.0, 4.2], WAL3),
        ([wx - 4.0, 10.6, -0.4, 28.0, 1.4, 5.0], WAL3),
        ([wx - 3.4, 38.0, -0.2, 26.8, 1.4, 4.2], WAL3),
        ([wx + 9.4, 12.0, -1.9, 1.2, 26.0, 0.8], LEAD),
        ([wx, 22.0, -1.9, 20.0, 1.0, 0.8], LEAD),
        ([wx, 31.6, -1.9, 20.0, 1.0, 0.8], LEAD),
        ([wx - 4.0, 0.0, -0.2, 28.0, 10.6, 3.4], WAL),
    ]);
    if wall.open {
        m.clear([wx, 12.0, -1.6, 20.0, 26.0, 0.4], 0xe8_dcc0, 0.1);
    } else if wall.day {
        m.lit([wx, 12.0, -1.5, 20.0, 26.0, 0.2], 0xbc_d6e6);
        m.lit([wx + 11.0, 12.0, -1.4, 7.0, 9.0, 0.3], 0x6f_9a6a);
        m.lit([wx + 13.0, 21.0, -1.4, 3.0, 3.0, 0.3], 0x7f_aa74);
    } else {
        m.lit([wx, 12.0, -1.5, 20.0, 26.0, 0.2], 0x14_1d3a);
        m.lit([wx + 12.0, 26.0, -1.4, 4.0, 4.0, 0.3], 0xf7_ebc0);
        for (along, up) in [(3.0, 18.0), (6.0, 30.0), (15.0, 20.0)] {
            m.lit([wx + along, up, -1.3, 0.9, 0.9, 0.3], 0xc9_d6f2);
        }
    }
}

/// A chess table with a game on it.
fn chess(m: &mut Mason, x: f32, z: f32) {
    m.b([x + 80.0, 6.0, z + 42.0, 22.0, 1.2, 11.0], WAL);
    for px in [x + 81.0, x + 99.6] {
        for pz in [z + 43.0, z + 50.6] {
            m.b([px, 0.0, pz, 1.4, 6.0, 1.4], WAL);
        }
    }
    for i in steps(16) {
        let (along, back) = (i % 4.0, (i / 4.0).floor());
        let square = [
            x + 86.0 + along * 2.5,
            7.2,
            z + 43.0 + back * 2.2,
            2.5,
            0.12,
            2.2,
        ];
        m.b(square, pick([BLACK, PALE], along + back));
    }
    let men = [
        (86.6, 43.4, BLACK),
        (91.6, 45.6, PALE),
        (94.0, 47.8, BLACK),
        (89.0, 49.9, PALE),
    ];
    for (along, back, color) in men {
        m.b([x + along, 7.3, z + back, 1.2, 2.2, 1.2], color);
    }
}

/// A side table with a lamp on it.
fn side_table(m: &mut Mason, x: f32, z: f32) {
    m.b([x + 47.0, 0.0, z + 24.0, 8.0, 1.0, 8.0], WAL);
    m.b([x + 50.2, 1.0, z + 27.2, 1.6, 8.0, 1.6], WAL);
    m.b([x + 46.0, 9.0, z + 23.0, 10.0, 1.0, 10.0], WAL2);
    m.b([x + 50.4, 10.0, z + 27.4, 1.2, 5.0, 1.2], BRASS);
    let shade = [x + 47.4, 14.6, z + 24.4, 7.2, 4.6, 7.2];
    m.lit_tp(shade, 0xff_e6b0, [0.6, 0.6]);
}

/// The medallion and the fringes of a rug.
fn pattern(m: &mut Mason, x: f32, z: f32) {
    let gold = 0xd8_b470;
    m.at([x, 0.72, z + 36.0], [0.785, 0.0, 0.0], |m| {
        m.b([-7.0, 0.0, -7.0, 14.0, 0.12, 14.0], gold);
        m.b([-4.0, 0.12, -4.0, 8.0, 0.1, 8.0], NAVY);
    });
    for (along, back) in [(-20.0, 24.0), (17.0, 24.0), (-20.0, 45.0), (17.0, 45.0)] {
        m.b([x + along, 0.72, z + back, 3.0, 0.12, 3.0], gold);
    }
    for i in steps(12) {
        let at = z + 15.6 + i * 3.5;
        m.b([x - 31.6, 0.3, at, 1.6, 0.2, 2.2], 0xe6_d6b0);
        m.b([x + 30.0, 0.3, at, 1.6, 0.2, 2.2], 0xe6_d6b0);
    }
}

impl Style for Library {
    fn lamp(&self) -> u32 {
        0xff_cf8f
    }
    fn glow(&self) -> u32 {
        0xff_e2a8
    }
    fn ground(&self) -> f32 {
        -13.0
    }
    fn bed(&self) -> f32 {
        3.6
    }
    fn wall(&self, color: u32) -> u32 {
        mix(color, 0x2a_2420, 0.5)
    }
    fn lounge_wall(&self) -> u32 {
        0x2f_5a44
    }
    fn wood(&self) -> &'static [u32] {
        &WOOD
    }
    fn roof_colors(&self) -> Roof {
        Roof {
            ceiling: 0xe6_dcc6,
            rail: WAL,
            beam: WAL2,
            cord: BRASS,
            shade: WAL3,
            bulb: 0xff_e6b0,
        }
    }
    fn front_colors(&self) -> Front {
        Front {
            cap: WAL3,
            end: 0x3a_3430,
            door: WAL,
            knob: BRASS,
        }
    }

    fn base(&self, m: &mut Mason, wide: f32, _round: crate::workshop::Scenery) {
        m.b([-10.0, -13.0, -12.0, wide + 20.0, 5.0, 172.0], 0x3b_3a3e);
        m.b([-6.0, -8.0, -8.0, wide + 12.0, 6.0, 164.0], 0x4a_494e);
        m.b([-4.0, -2.0, -6.0, wide + 8.0, 2.0, 160.0], LEAD);
    }

    /// Parquet: squares of three boards, laid by turns along and across.
    fn floor(&self, m: &mut Mason, x: f32, z: f32, _wide: f32) {
        for i in steps(12) {
            for r in steps(4) {
                let (tx, tz) = (x + i * 15.0, z + r * 15.5);
                let shade = chance(i * 3.7 + r * 9.1 + x + z);
                for k in steps(3) {
                    if (i + r) % 2.0 > 0.5 {
                        let board = [tx, 0.0, tz + k * 5.17, 14.9, 0.3, 5.0];
                        m.b(board, mix(0x7a_5234, 0x6a_4428, (shade + k * 0.37) % 1.0));
                    } else {
                        let board = [tx + k * 5.0, 0.0, tz, 4.85, 0.3, 15.4];
                        m.b(board, mix(0x8a_6038, 0x74_502e, (shade + k * 0.41) % 1.0));
                    }
                }
            }
        }
    }

    fn corridor(&self, m: &mut Mason, wide: f32) {
        let mut i = 0.0;
        while i * 8.0 < wide {
            let long = (wide - i * 8.0).min(7.9);
            for r in steps(3) {
                let tile = [i * 8.0, 0.0, 62.0 + r * 8.0, long, 0.3, 7.9];
                m.b(tile, pick([BLACK, PALE], i + r));
            }
            i += 1.0;
        }
        m.b([0.0, 0.3, 61.7, wide, 0.1, 0.6], BRASS);
        m.b([0.0, 0.3, 85.7, wide, 0.1, 0.6], BRASS);
    }

    /// A trolley of books.
    fn cart(&self, m: &mut Mason, x: f32) {
        for (px, pz) in [(0.6, 72.6), (22.4, 72.6), (0.6, 80.4), (22.4, 80.4)] {
            m.b([x + px, 1.6, pz, 1.0, 10.0, 1.0], BRASS);
            m.b([x + px - 0.2, 0.0, pz - 0.2, 1.4, 1.6, 1.4], 0x2a_2a2a);
        }
        m.b([x, 10.0, 72.0, 24.0, 1.2, 10.0], WAL2);
        m.b([x + 0.6, 3.0, 72.6, 22.8, 1.0, 8.8], WAL2);
        for i in steps(4) {
            let book = [x + 3.0, 11.2 + i * 1.5, 74.0 - i % 2.0 * 0.6, 9.0, 1.4, 6.0];
            m.b(book, pick(BOOKS, i * 3.0));
        }
        for i in steps(3) {
            let book = [x + 14.6 + i % 2.0, 11.2 + i * 1.3, 74.6, 7.0, 1.2, 5.4];
            m.b(book, pick(BOOKS, i * 2.0 + 1.0));
        }
        for i in steps(7) {
            let book = [
                x + 2.4 + i * 2.8,
                4.0,
                74.0,
                2.4,
                4.6 + chance(i) * 1.2,
                6.0,
            ];
            m.b(book, pick(BOOKS, i * 5.0 + 2.0));
        }
    }

    fn cushion(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 12.0, 0.3, z - 7.0, 24.0, 3.4, 13.0], 0x7a_2a3a);
        m.b([x - 10.0, 3.6, z - 5.0, 20.0, 0.5, 9.0], 0x8f_3a4a);
        for (along, back) in [(-12.6, -7.6), (11.0, -7.6), (-12.6, 4.8), (11.0, 4.8)] {
            m.b([x + along, 0.3, z + back, 1.6, 1.6, 1.6], BRASS);
        }
    }

    fn back(&self, m: &mut Mason, wall: &Wall) {
        let (x, c) = (wall.x, wall.color);
        let wx = x + 82.0;
        m.holed(
            [x - 2.0, 0.0, -3.0, ROOM, 40.0, 3.0],
            c,
            [wx, 12.0, 20.0, 26.0],
        );
        // The corners of the hole, stepped into an arch.
        for (up, high, inner) in [(32.0, 2.5, 1.5), (34.5, 2.0, 4.5), (36.5, 1.5, 8.0)] {
            m.b([wx, up, -3.0, inner, high, 3.0], c);
            m.b([wx + 20.0 - inner, up, -3.0, inner, high, 3.0], c);
        }
        bookcase(m, x - 2.0, 78.0);
        bookcase(m, x + 108.0, 72.0);
        m.b([x - 2.0, 35.4, -0.2, ROOM, 1.6, 4.6], WAL3);
        for i in steps(30) {
            m.b([x + i * 6.07, 34.2, 3.4, 3.0, 1.2, 0.8], WAL3);
        }
        m.b([x - 2.0, 40.0, -3.4, ROOM, 1.4, 4.0], WAL3);
        window(m, wx, wall);
    }

    /// A portrait in a brass frame.
    fn sign_depth(&self) -> f32 {
        4.3
    }

    fn art(&self, m: &mut Mason, x: f32) {
        m.all(&[
            ([x, 15.0, 3.7, 12.0, 14.0, 0.8], BRASS),
            ([x + 1.0, 16.0, 4.3, 10.0, 12.0, 0.3], 0x2a_3a34),
            ([x + 4.5, 22.4, 4.5, 3.0, 3.2, 0.2], 0xe0_b89a),
            ([x + 3.0, 16.0, 4.5, 6.0, 5.6, 0.2], OX),
            ([x + 4.2, 25.4, 4.5, 3.6, 1.0, 0.2], 0x3a_2a20),
        ]);
    }

    /// A balustrade between two posts with brass knobs.
    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        m.b([from, 0.0, 60.0, long, 1.4, 2.0], WAL2);
        m.b([from, 7.0, 59.6, long, 1.2, 2.8], WAL3);
        for i in steps(((long - 4.0) / 4.2).floor() as u8) {
            let px = from + 3.0 + i * 4.2;
            m.b([px + 0.3, 1.4, 60.6, 1.0, 5.6, 0.8], 0x7a_5234);
            m.b([px, 3.2, 60.4, 1.6, 1.8, 1.2], 0x7a_5234);
        }
        for px in [from, from + long - 2.6] {
            m.b([px, 0.0, 59.6, 2.6, 9.4, 2.8], WAL);
            m.b([px + 0.3, 9.4, 59.9, 2.0, 1.6, 2.2], BRASS);
        }
    }

    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        let z = wall.z;
        for (from, wide) in [(wall.x - 2.0, 80.0), (wall.x + 102.0, 76.0)] {
            m.b([from, 0.0, z - 2.0, wide, 10.0, 2.0], WAL);
            for i in steps(4) {
                let panel = [
                    from + 2.0 + i * wide / 4.0,
                    2.0,
                    z - 2.3,
                    wide / 4.0 - 4.0,
                    6.0,
                    2.6,
                ];
                m.b(panel, WAL2);
            }
            m.b([from, 10.0, z - 2.4, wide, 1.0, 2.8], WAL3);
            let gap = (wide - 1.6) / 4.0;
            for p in steps(5) {
                let px = from + p * gap;
                m.b([px, 11.0, z - 1.8, 1.6, 25.0, 1.6], WAL);
                if p < 4.0 {
                    m.b([px + 1.6, 33.4, z - 1.6, 2.4, 2.6, 1.2], WAL);
                    m.b([px + gap - 2.4, 33.4, z - 1.6, 2.4, 2.6, 1.2], WAL);
                }
            }
            m.b([from, 36.0, z - 2.0, wide, 2.4, 2.0], WAL);
            m.clear([from, 11.0, z - 1.3, wide, 25.0, 0.6], 0xe8_dcc0, 0.12);
        }
    }

    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 3.0, 0.0, z, 2.0, 9.0, 62.0], WAL);
        m.b([x - 3.4, 9.0, z, 2.8, 1.0, 62.0], WAL3);
    }

    fn curb(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, DEPTH - 1.0, wide, 3.0, 2.0], WAL);
        m.b([0.0, 3.0, DEPTH - 1.2, wide, 0.5, 2.4], BRASS);
    }

    fn rug(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        let cream = 0xe6_d6b0;
        m.all(&[
            ([x - 30.0, 0.3, z + 15.0, 60.0, 0.3, 42.0], NAVY),
            (
                [x - 27.5, 0.5, z + 17.5, 55.0, 0.2, 37.0],
                mix(rug, 0x6a_1f24, 0.55),
            ),
            ([x - 24.0, 0.72, z + 21.0, 48.0, 0.1, 0.8], cream),
            ([x - 24.0, 0.72, z + 50.2, 48.0, 0.1, 0.8], cream),
            ([x - 24.0, 0.72, z + 21.0, 0.8, 0.1, 30.0], cream),
            ([x + 23.2, 0.72, z + 21.0, 0.8, 0.1, 30.0], cream),
        ]);
        pattern(m, x, z);
    }

    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, _rug: u32) {
        m.b([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], WAL2);
        m.b([x - 18.0, 29.2, z + 6.6, 36.0, 1.0, 0.4], BRASS);
        if upper {
            m.b([x - 15.0, 25.0, z + 3.6, 1.0, 3.0, 3.4], BRASS);
            m.b([x + 14.0, 25.0, z + 3.6, 1.0, 3.0, 3.4], BRASS);
        } else {
            m.b([x - 17.6, 0.0, z + 1.4, 1.4, 28.0, 1.4], WAL);
            m.b([x + 16.2, 0.0, z + 1.4, 1.4, 28.0, 1.4], WAL);
            m.b([x - 17.9, 14.0, z + 1.1, 2.0, 1.0, 2.0], BRASS);
            m.b([x + 15.9, 14.0, z + 1.1, 2.0, 1.0, 2.0], BRASS);
        }
    }

    /// A partners' desk with a leather top.
    fn desk(&self, m: &mut Mason, x: f32, z: f32, _rug: u32) {
        m.b([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], WAL);
        m.b([x - 17.0, 10.4, z + 11.6, 34.0, 0.06, 9.0], GREEN);
        for px in [x - 21.0, x + 7.0] {
            m.b([px, 0.0, z + 11.0, 14.0, 9.0, 10.0], WAL2);
            for i in steps(3) {
                m.b([px + 1.0, 1.0 + i * 2.7, z + 21.0, 12.0, 2.2, 0.4], WAL);
                m.b([px + 6.2, 1.8 + i * 2.7, z + 21.4, 1.6, 0.7, 0.5], BRASS);
            }
        }
        m.b([x - 7.0, 3.0, z + 11.0, 14.0, 6.0, 1.0], WAL);
        m.b([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], PAPER);
        m.b([x - 6.0, 0.3, z + 1.0, 12.0, 8.6, 8.0], DARK);
        m.b([x - 6.5, 8.4, z + 0.6, 13.0, 1.0, 8.8], OX);
    }

    /// A leather wing chair.
    fn chair(&self, m: &mut Mason, x: f32, z: f32, _cloth: u32) {
        m.b([x - 6.5, 9.4, z + 0.2, 13.0, 14.0, 1.8], OX);
        m.b([x - 7.6, 13.0, z + 0.2, 1.6, 10.0, 5.0], OX);
        m.b([x + 6.0, 13.0, z + 0.2, 1.6, 10.0, 5.0], OX);
        m.tp([x - 5.5, 23.4, z + 0.2, 11.0, 1.6, 1.8], OX, [0.7, 1.0]);
        m.b([x - 8.6, 12.4, z + 2.0, 2.0, 1.4, 7.0], 0x5a_2222);
        m.b([x + 6.6, 12.4, z + 2.0, 2.0, 1.4, 7.0], 0x5a_2222);
        for i in steps(4) {
            m.b([x - 4.8 + i * 3.0, 22.0, z + 2.0, 0.8, 0.8, 0.3], BRASS);
        }
    }

    fn things(&self, m: &mut Mason, x: f32, z: f32, _aisle: bool) {
        m.all(&[
            ([x - 12.4, 10.4, z + 12.4, 2.4, 2.0, 2.4], NAVY),
            ([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], 0x2c_3238),
            ([x - 14.0, 10.4, z + 16.6, 5.0, 1.2, 4.0], 0x7a_2a2a),
            ([x - 13.6, 11.6, z + 16.8, 4.4, 1.0, 3.6], GREEN),
            ([x + 11.4, 10.4, z + 12.0, 2.6, 1.8, 2.6], PAPER),
            ([x + 11.8, 12.2, z + 12.4, 1.8, 0.2, 1.8], 0x6a_3a1a),
        ]);
        m.at([x - 11.2, 12.4, z + 13.6], [0.0, -0.3, 0.2], |m| {
            m.b([-0.2, 0.0, -0.2, 0.4, 4.4, 0.4], PAPER);
        });
    }

    fn lamp_stand(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 15.6, 10.4, z + 13.0, 4.8, 0.8, 4.0], BRASS);
        m.b([x + 17.6, 11.2, z + 14.6, 0.8, 5.4, 0.8], BRASS);
    }

    /// A green shade, with the light under it.
    fn lamp_head(&self, out: &mut Blocks, x: f32, z: f32, on: bool) {
        let here = &Place::HERE;
        let shade = [x + 13.6, 16.6, z + 12.4, 8.8, 3.2, 5.2];
        let top = [0.8, 0.6, 0.0, 0.0];
        if on {
            out.lit_narrowed(here, shade, 0x4f_cf8f, top);
            out.lit(here, [x + 14.6, 16.3, z + 13.2, 6.8, 0.3, 3.6], 0xff_f0c8);
        } else {
            out.narrowed(here, shade, 0x2a_6a4a, top);
        }
    }

    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x + 18.0, 16.0, z + 16.0]
    }

    /// A globe in a brass ring.
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 4.0, 0.0, z - 1.0, 8.0, 1.2, 2.0], WAL2);
        m.b([x - 1.0, 0.0, z - 4.0, 2.0, 1.2, 8.0], WAL2);
        m.b([x - 0.8, 1.2, z - 0.8, 1.6, 10.4, 1.6], WAL2);
        for (i, wide) in (0u8..).zip([5.0, 8.0, 9.4, 8.0, 5.0]) {
            let slice = [
                x - wide / 2.0,
                13.0 + f32::from(i) * 2.0,
                z - wide / 2.0,
                wide,
                2.0,
                wide,
            ];
            m.b(slice, 0x3a_6a8a);
        }
        m.all(&[
            ([x - 2.0, 17.0, z + 4.6, 4.0, 3.0, 0.4], 0x6f_9a5a),
            ([x + 1.0, 15.0, z + 4.1, 2.6, 2.0, 0.4], 0x6f_9a5a),
            ([x - 4.9, 16.0, z - 1.0, 0.4, 3.0, 3.0], 0x6f_9a5a),
            ([x + 4.5, 18.0, z - 2.0, 0.4, 2.6, 3.0], 0x6f_9a5a),
            ([x - 5.6, 12.2, z - 0.5, 0.8, 11.6, 1.0], BRASS),
            ([x + 4.8, 12.2, z - 0.5, 0.8, 11.6, 1.0], BRASS),
            ([x - 5.6, 23.4, z - 0.5, 11.2, 0.8, 1.0], BRASS),
            ([x - 5.6, 11.6, z - 0.5, 11.2, 0.8, 1.0], BRASS),
        ]);
    }

    /// A tall case of books, with a ladder against it in the upper rooms.
    fn books(&self, m: &mut Mason, x: f32, z: f32, seed: f32) {
        m.all(&[
            ([x + 2.0, 0.0, z + 1.0, 17.0, 36.0, 1.0], DARK),
            ([x + 2.0, 0.0, z + 1.0, 1.4, 36.0, 8.0], WAL2),
            ([x + 17.6, 0.0, z + 1.0, 1.4, 36.0, 8.0], WAL2),
            ([x + 1.4, 36.0, z + 0.6, 18.2, 1.6, 9.0], WAL3),
        ]);
        for s in steps(5) {
            m.b([x + 2.0, s * 8.6, z + 1.0, 17.0, 1.2, 8.0], WAL2);
            for k in steps(if s < 4.0 { 6 } else { 0 }) {
                let high = 4.6 + chance(k + s * 7.0 + seed) * 2.2;
                let book = [x + 4.0 + k * 2.2, s * 8.6 + 1.2, z + 2.4, 1.9, high, 5.0];
                m.b(book, pick(BOOKS, k * 3.0 + s * 5.0 + seed));
            }
        }
        if z < 1.0 {
            m.at([x + 21.0, 0.0, z + 11.0], [0.0, -0.2, 0.0], |m| {
                m.b([0.0, 0.0, 0.0, 0.9, 34.0, 0.9], WAL3);
                m.b([5.4, 0.0, 0.0, 0.9, 34.0, 0.9], WAL3);
                for i in steps(7) {
                    m.b([0.9, 3.0 + i * 4.4, 0.1, 4.5, 0.7, 0.7], WAL3);
                }
            });
        }
    }

    /// A buttoned sofa, a game of chess and a reading lamp.
    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        let (green, dark, button) = (GREEN, 0x24_4034, 0x16_281f);
        m.b([x + 62.0, 2.0, z + 20.0, 58.0, 6.0, 14.0], green);
        m.b([x + 62.0, 8.0, z + 20.0, 58.0, 8.0, 4.0], dark);
        for px in [x + 58.0, x + 118.0] {
            m.b([px + 1.0, 2.0, z + 20.0, 5.0, 9.0, 15.0], dark);
            m.b([px + 0.4, 10.6, z + 19.6, 6.2, 2.4, 15.8], green);
        }
        for i in steps(9) {
            for j in steps(2) {
                let at = [x + 66.6 + i * 6.0, 10.4 + j * 3.0, z + 24.0, 0.8, 0.8, 0.3];
                m.b(at, button);
            }
        }
        m.b([x + 81.2, 8.0, z + 24.0, 0.5, 0.3, 10.0], button);
        m.b([x + 100.2, 8.0, z + 24.0, 0.5, 0.3, 10.0], button);
        for px in [x + 62.0, x + 118.4] {
            for pz in [z + 20.4, z + 32.4] {
                m.b([px, 0.0, pz, 1.6, 2.0, 1.6], BRASS);
            }
        }
        chess(m, x, z);
        side_table(m, x, z);
    }

    fn lounge_rug(&self) -> u32 {
        GREEN
    }

    fn lounge_lights(&self, x: f32, z: f32, lights: &mut Lights) {
        lights.lamps.push(Lamp {
            at: [x + 51.0, 24.0, z + 30.0],
            color: 0xff_cf8f,
            bright: (0.14, 1.3),
            reach: 70.0,
        });
        lights.glows.push(Glow {
            at: [x + 51.0, 17.0, z + 28.6],
            size: 11.0,
            color: 0xff_e2a8,
            strength: (0.25, 0.7),
        });
    }

    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), side: f32) {
        let inner = if side < 0.0 { x + 3.0 } else { x - 0.6 };
        m.all(&[
            ([x, 0.0, -3.0, 3.0, 40.0, 65.0], upper),
            ([x, 0.0, LOWER, 3.0, 40.0, 63.0], lower),
            ([x - 0.2, 40.0, -3.4, 3.4, 1.4, 65.4], WAL3),
            ([x - 0.2, 40.0, LOWER - 0.4, 3.4, 1.4, 63.4], WAL3),
            ([inner, 0.0, -3.0, 0.6, 12.0, 65.0], WAL),
            ([inner, 0.0, LOWER, 0.6, 12.0, 63.0], WAL),
            ([inner - 0.2, 12.0, -3.0, 1.0, 0.8, 65.0], BRASS),
            ([inner - 0.2, 12.0, LOWER, 1.0, 0.8, 63.0], BRASS),
        ]);
    }

    fn roof(&self, m: &mut Mason, wide: f32, day: bool, open: bool) {
        super::today::roof(m, &self.roof_colors(), wide, day, open);
        for i in steps(5) {
            m.ceil([-3.0, 39.2, 6.0 + i * 13.0, wide + 6.0, 2.0, 1.6], WAL2);
        }
        for i in steps(4) {
            m.ceil([-3.0, 39.2, 98.0 + i * 13.0, wide + 6.0, 2.0, 1.6], WAL2);
        }
    }

    fn bench(&self, out: &mut Blocks, at: &Place) {
        super::today::bench(out, at, WAL, OX);
    }

    fn in_the_way(&self, spot: &Spot, solid: &mut Vec<[f32; 4]>) {
        if spot.room.is_none() {
            let (x, z) = (spot.x, spot.z);
            solid.push([x + 58.0, z + 20.0, x + 125.0, z + 36.0]);
            solid.push([x + 80.0, z + 42.0, x + 102.0, z + 53.0]);
            solid.push([x + 46.0, z + 23.0, x + 56.0, z + 33.0]);
        }
    }
}
