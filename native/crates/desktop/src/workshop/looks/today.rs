//! Today's look: warm wood, as the workshop has always been.

use super::mason::Mason;
use super::{Front, Roof, Wall, DEPTH, LOWER, ROOM};
use crate::workshop::blocks::{chance, mix, Blocks, Place, Size};

pub const LAMP: u32 = 0xff_b765;
pub const CUT: u32 = 0xb9_8e68;
const FRAME: u32 = 0x4a_3a30;
const LOW_WALL: u32 = 0x7a_5d48;
pub const LOUNGE: u32 = 0x4c_6242;
/// The colours that are wood wherever they stand.
pub const WOOD: [u32; 14] = [
    CUT, 0x6e_4a34, 0xa8_7a50, 0xb9_8352, 0x7e_5334, 0xc0_8a58, 0x8a_5b38, 0x74_492b, 0x4b_3122,
    0x5b_3d2b, 0xd2_9c68, 0x8a_5d37, LOW_WALL, FRAME,
];
pub const ROOF: Roof = Roof {
    ceiling: 0xe6_d3b8,
    rail: 0x7e_5334,
    beam: 0x8a_5b38,
    cord: 0x2a_2a2a,
    shade: 0x2f_4a43,
    bulb: 0xff_e2ae,
};
pub const FRONT: Front = Front {
    cap: CUT,
    end: 0x59_626b,
    door: 0x5b_3d2b,
    knob: 0xd9_a441,
};

pub fn base(m: &mut Mason, wide: f32) {
    m.b([-6.0, -9.0, -8.0, wide + 12.0, 7.0, 164.0], 0x2e_3a33);
    m.b([-4.0, -2.0, -6.0, wide + 8.0, 2.0, 160.0], 0x5a_463a);
}

pub fn floor(m: &mut Mason, x: f32, z: f32, wide: f32) {
    for row in 0..13u8 {
        let down = f32::from(row) * 5.0;
        let deep = (62.0 - down).min(4.8);
        let mut from = x - (f32::from(row) * 37.0) % 64.0;
        while from < x + wide {
            let (start, end) = (from.max(x), (from + 63.7).min(x + wide));
            if end > start {
                let shade = chance(from * 3.1 + f32::from(row) * 17.0 + z);
                let color = mix(0xa5_734e, 0x8e_5f3e, shade);
                let board = [start, 0.0, z + down, end - start, 0.3, deep];
                m.out.wood(&Place::HERE, board, color);
            }
            from += 64.0;
        }
    }
}

pub fn corridor(m: &mut Mason, wide: f32) {
    let tiles = (wide / 11.375).round();
    let mut at = 0.0;
    while at < tiles {
        let colors = [0x6f_7b76, 0x5f_6b66];
        let odd = usize::from(at % 2.0 > 0.5);
        let x = at * 11.375;
        m.b([x, 0.0, 62.0, 11.0, 0.3, 11.7], colors[odd]);
        m.b([x, 0.0, 74.0, 11.0, 0.3, 11.7], colors[1 - odd]);
        at += 1.0;
    }
}

pub fn cart(m: &mut Mason, x: f32) {
    m.all(&[
        ([x, 9.0, 72.0, 24.0, 1.4, 10.0], 0xd2_9c68),
        ([x + 1.0, 3.0, 73.0, 22.0, 6.0, 8.0], 0x8a_5d37),
        ([x + 2.0, 0.0, 74.0, 3.0, 3.0, 3.0], 0x2a_2a2a),
        ([x + 19.0, 0.0, 74.0, 3.0, 3.0, 3.0], 0x2a_2a2a),
        ([x + 4.0, 10.4, 74.0, 7.0, 6.0, 6.0], 0xd3_d8dc),
        ([x + 11.0, 13.0, 76.0, 2.4, 1.6, 1.6], 0xd3_d8dc),
        ([x + 6.0, 16.4, 75.6, 3.0, 1.2, 3.0], 0x8e_969c),
        ([x + 15.0, 10.4, 74.0, 2.8, 2.8, 2.8], 0xef_e6d6),
        ([x + 19.0, 10.4, 76.0, 2.8, 2.8, 2.8], 0xef_e6d6),
    ]);
}

pub fn cushion(m: &mut Mason, x: f32, z: f32) {
    m.b([x - 13.0, 0.3, z - 8.0, 26.0, 2.4, 15.0], 0x7a_4b6b);
    m.b([x - 11.0, 2.0, z - 6.0, 22.0, 1.6, 11.0], 0xa5_6d92);
}

/// The skirting, the rail and the cap of a back wall.
fn panelling(m: &mut Mason, x: f32) {
    m.all(&[
        ([x - 2.0, 0.0, -0.2, ROOM, 12.0, 0.8], 0x6e_4a34),
        ([x - 2.0, 12.0, -0.2, ROOM, 1.0, 1.3], 0xa8_7a50),
        ([x - 2.0, 40.0, -3.4, ROOM, 1.4, 4.0], CUT),
    ]);
    for at in 0..19u8 {
        let along = x + 4.0 + f32::from(at) * 9.0;
        m.b([along, 1.0, 0.5, 0.5, 11.0, 0.3], 0x5a_3b29);
    }
}

pub fn back(m: &mut Mason, wall: &Wall) {
    let x = wall.x;
    let all = [x - 2.0, 0.0, -3.0, ROOM, 40.0, 3.0];
    if wall.open {
        m.holed(all, wall.color, [x + 78.0, 16.0, 26.0, 18.0]);
    } else {
        m.b(all, wall.color);
    }
    panelling(m, x);
    window(m, x + 78.0, wall);
}

fn window(m: &mut Mason, x: f32, wall: &Wall) {
    let wood = 0xa8_7a50;
    m.all(&[
        ([x - 1.0, 15.0, -0.4, 28.0, 1.4, 2.6], wood),
        ([x - 1.0, 34.0, -0.4, 28.0, 1.4, 1.6], wood),
        ([x - 1.0, 15.0, -0.4, 1.4, 20.0, 1.6], wood),
        ([x + 25.6, 15.0, -0.4, 1.4, 20.0, 1.6], wood),
        ([x + 12.3, 15.0, -0.2, 1.2, 20.0, 1.0], wood),
    ]);
    if wall.open {
        m.clear([x, 16.0, -1.6, 26.0, 18.0, 0.4], 0xcf_e9f5, 0.1);
    } else if wall.day {
        m.lit([x, 16.0, -0.1, 26.0, 18.0, 0.2], 0xa9_d3ec);
        m.lit([x + 4.0, 27.0, 0.0, 9.0, 2.4, 0.3], 0xff_ffff);
        m.lit([x + 6.0, 29.0, 0.0, 5.0, 1.6, 0.3], 0xff_ffff);
        m.lit([x, 16.0, 0.0, 26.0, 5.0, 0.3], 0x8d_b88a);
    } else {
        m.lit([x, 16.0, -0.1, 26.0, 18.0, 0.2], 0x1b_2c4f);
        m.lit([x + 17.0, 26.0, 0.0, 5.0, 5.0, 0.3], 0xf7_ebc0);
        for (along, up) in [(4.0, 28.0), (9.0, 23.0), (15.0, 20.0)] {
            m.lit([x + along, up, 0.0, 1.0, 1.0, 0.3], 0xc9_d6f2);
        }
    }
}

/// A picture of hills in a frame.
pub fn art(m: &mut Mason, x: f32) {
    m.all(&[
        ([x, 17.0, -0.1, 12.0, 10.0, 0.8], 0x5b_3d2b),
        ([x + 0.9, 17.9, 0.5, 10.2, 8.2, 0.4], 0xf0_d9a8),
        ([x + 0.9, 17.9, 0.7, 10.2, 2.6, 0.4], 0x5e_8f6a),
        ([x + 5.0, 20.5, 0.7, 4.6, 1.6, 0.4], 0x7f_a97c),
        ([x + 2.0, 22.6, 0.7, 2.0, 2.0, 0.4], 0xe8_7f4a),
    ]);
}

pub fn low(m: &mut Mason, from: f32, long: f32) {
    m.b([from, 0.0, 60.0, long, 7.0, 2.0], LOW_WALL);
    m.b([from, 7.0, 59.6, long, 1.0, 2.8], CUT);
}

pub fn glass_wall(m: &mut Mason, wall: &Wall) {
    let (x, z) = (wall.x, wall.z);
    for (from, wide) in [(x - 2.0, 80.0), (x + 102.0, 76.0)] {
        m.all(&[
            ([from, 0.0, z - 2.0, wide, 9.0, 2.0], wall.color),
            ([from, 9.0, z - 2.4, wide, 1.0, 2.8], CUT),
            ([from, 37.0, z - 1.8, wide, 1.2, 1.6], FRAME),
        ]);
        for post in 0..3u8 {
            let along = from + f32::from(post) * wide / 2.0 - 0.6;
            m.b([along, 10.0, z - 1.6, 1.2, 27.0, 1.2], FRAME);
        }
        m.clear([from, 10.0, z - 1.3, wide, 27.0, 0.6], 0xcf_e9f5, 0.1);
    }
}

pub fn divider(m: &mut Mason, x: f32, z: f32) {
    m.b([x - 3.0, 0.0, z, 2.0, 9.0, 62.0], LOW_WALL);
    m.b([x - 3.4, 9.0, z, 2.8, 1.0, 62.0], CUT);
}

pub fn curb(m: &mut Mason, wide: f32) {
    m.b([0.0, 0.0, DEPTH - 1.0, wide, 3.0, 2.0], LOW_WALL);
    m.b([0.0, 3.0, DEPTH - 1.4, wide, 0.8, 2.8], CUT);
}

pub fn rug(m: &mut Mason, x: f32, z: f32, rug: u32) {
    let line = mix(rug, 0xf4_ddb8, 0.4);
    m.all(&[
        (
            [x - 30.0, 0.3, z + 15.0, 60.0, 0.3, 42.0],
            mix(rug, 0, 0.25),
        ),
        ([x - 28.6, 0.5, z + 16.4, 57.2, 0.25, 39.2], rug),
        ([x - 26.0, 0.7, z + 19.0, 52.0, 0.1, 34.0], line),
        ([x - 25.0, 0.75, z + 20.0, 50.0, 0.1, 32.0], rug),
    ]);
}

pub fn shelf(m: &mut Mason, x: f32, z: f32, upper: bool) {
    let (from, high) = if upper { (24.0, 4.0) } else { (0.0, 28.0) };
    m.all(&[
        ([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], 0xb9_8352),
        ([x - 17.0, from, z + 1.4, 1.2, high, 1.4], 0x7e_5334),
        ([x + 15.8, from, z + 1.4, 1.2, high, 1.4], 0x7e_5334),
    ]);
}

pub fn desk(m: &mut Mason, x: f32, z: f32, rug: u32) {
    m.all(&[
        ([x - 6.0, 0.3, z + 1.0, 12.0, 8.6, 8.0], 0x5a_4636),
        ([x - 6.5, 8.4, z + 0.6, 13.0, 1.0, 8.8], rug),
        ([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], 0xc0_8a58),
        ([x - 21.0, 1.0, z + 11.0, 42.0, 8.0, 10.0], 0x8a_5b38),
        ([x - 19.0, 2.4, z + 21.0, 18.0, 5.4, 0.4], 0x74_492b),
        ([x + 1.0, 2.4, z + 21.0, 18.0, 5.4, 0.4], 0x74_492b),
        ([x - 11.5, 4.8, z + 21.4, 3.0, 1.0, 0.6], 0xd9_a441),
        ([x + 8.5, 4.8, z + 21.4, 3.0, 1.0, 0.6], 0xd9_a441),
        ([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], 0xf3_eadb),
    ]);
}

pub fn lamp_stand(m: &mut Mason, x: f32, z: f32) {
    m.b([x + 16.0, 10.4, z + 13.0, 4.0, 0.6, 4.0], 0x33_383d);
    m.b([x + 17.6, 11.0, z + 14.6, 0.8, 7.0, 0.8], 0x33_383d);
}

pub fn lamp_head(out: &mut Blocks, x: f32, z: f32, on: bool) {
    let head = [x + 14.0, 17.6, z + 13.0, 6.0, 3.0, 4.0];
    if on {
        out.lit(&Place::HERE, head, 0xff_e0a0);
    } else {
        out.solid(&Place::HERE, head, 0x7a_6a4c);
    }
}

pub fn chair(m: &mut Mason, x: f32, z: f32, cloth: u32) {
    let dark = mix(cloth, 0x1a_1414, 0.35);
    m.all(&[
        ([x - 5.6, 11.5, z + 0.7, 11.2, 10.5, 1.3], cloth),
        (
            [x - 4.6, 12.6, z + 1.9, 9.2, 8.0, 0.4],
            mix(cloth, 0xff_ffff, 0.14),
        ),
        ([x - 1.0, 8.6, z + 0.5, 2.0, 4.0, 0.8], 0x33_383d),
        ([x - 9.4, 13.0, z + 3.0, 1.6, 0.9, 6.0], dark),
        ([x + 7.8, 13.0, z + 3.0, 1.6, 0.9, 6.0], dark),
        ([x - 9.0, 9.0, z + 5.4, 0.8, 4.0, 1.0], 0x33_383d),
        ([x + 8.2, 9.0, z + 5.4, 0.8, 4.0, 1.0], 0x33_383d),
    ]);
}

/// What lies on a desk: pens, a mouse, notes and a little cactus.
pub fn things(m: &mut Mason, x: f32, z: f32) {
    m.all(&[
        ([x - 12.4, 10.4, z + 12.4, 2.4, 2.8, 2.4], 0x3f_6f8f),
        ([x - 12.0, 12.6, z + 12.9, 0.4, 2.6, 0.4], 0xf2_c14e),
        ([x - 11.2, 12.6, z + 13.4, 0.4, 2.1, 0.4], 0xe0_4b3c),
        ([x - 11.0, 12.6, z + 12.6, 0.4, 2.9, 0.4], 0x5f_c08f),
        ([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], 0x2c_3238),
        ([x - 19.4, 10.8, z + 14.0, 4.4, 0.1, 0.4], 0x9a_9184),
        ([x - 19.4, 10.8, z + 15.2, 3.6, 0.1, 0.4], 0x9a_9184),
        ([x - 19.4, 10.8, z + 16.4, 4.0, 0.1, 0.4], 0x9a_9184),
        ([x - 13.4, 10.4, z + 17.4, 3.0, 0.3, 3.0], 0xff_d966),
        ([x + 11.6, 10.4, z + 12.0, 2.4, 2.0, 2.4], 0xc4_6a44),
        ([x + 12.0, 12.2, z + 12.4, 1.6, 2.6, 1.6], 0x4b_9159),
        ([x + 13.4, 13.0, z + 12.9, 0.9, 1.2, 0.7], 0x4b_9159),
    ]);
}

pub fn plant(m: &mut Mason, x: f32, z: f32) {
    m.b([x - 4.0, 0.0, z - 4.0, 8.0, 7.0, 8.0], 0xc4_6a44);
    m.b([x - 4.6, 6.0, z - 4.6, 9.2, 1.6, 9.2], 0xd9_8560);
    let leaves: [Size; 5] = [
        [-1.0, 7.0, -1.0, 2.0, 17.0, 2.0],
        [-5.0, 11.0, -2.0, 4.0, 8.0, 4.0],
        [1.0, 13.0, -2.0, 5.0, 9.0, 4.0],
        [-3.0, 15.0, 1.0, 5.0, 7.0, 4.0],
        [-2.0, 20.0, -3.0, 5.0, 6.0, 5.0],
    ];
    for (at, [a, b, c, w, h, d]) in leaves.into_iter().enumerate() {
        let color = [0x37_784a, 0x4b_9159][at % 2];
        m.b([x + a, b, z + c, w, h, d], color);
    }
}

pub fn books(m: &mut Mason, x: f32, z: f32, seed: f32) {
    const SPINES: [u32; 5] = [0xc7_583f, 0xd9_a441, 0x4c_8c86, 0x8a_6bb3, 0xd8_cdb8];
    m.all(&[
        ([x + 2.0, 0.0, z + 1.0, 17.0, 29.0, 1.0], 0x4b_3122),
        ([x + 2.0, 0.0, z + 1.0, 1.4, 29.0, 8.0], 0x5b_3d2b),
        ([x + 17.6, 0.0, z + 1.0, 1.4, 29.0, 8.0], 0x5b_3d2b),
    ]);
    for shelf in 0..4u8 {
        let up = f32::from(shelf) * 9.2;
        m.b([x + 2.0, up, z + 1.0, 17.0, 1.2, 8.0], 0x6e_4a34);
        for book in (0..6u8).filter(|_| shelf < 3) {
            let odd = chance(f32::from(book) + f32::from(shelf) * 7.0 + seed);
            let color = SPINES[usize::from(book * 2 + shelf) % 5];
            let along = x + 4.0 + f32::from(book) * 2.2;
            m.b([along, up + 1.2, z + 2.4, 1.9, 5.0 + odd * 2.4, 5.0], color);
        }
    }
}

/// A sofa and its cushions.
pub fn lounge(m: &mut Mason, x: f32, z: f32) {
    m.all(&[
        ([x + 62.0, 2.0, z + 20.0, 58.0, 6.0, 14.0], 0xb5_6a4a),
        ([x + 62.0, 8.0, z + 20.0, 58.0, 8.0, 4.0], 0xa3_5c3f),
        ([x + 60.0, 2.0, z + 20.0, 4.0, 10.0, 15.0], 0xa3_5c3f),
        ([x + 118.0, 2.0, z + 20.0, 4.0, 10.0, 15.0], 0xa3_5c3f),
        ([x + 66.0, 8.0, z + 24.0, 12.0, 6.0, 3.0], 0xe8_c79a),
        ([x + 104.0, 8.0, z + 24.0, 12.0, 6.0, 3.0], 0xe8_c79a),
    ]);
}

pub fn outer(m: &mut Mason, x: f32, upper: u32, lower: u32) {
    // Never wood, whatever the colour of the room.
    let here = &Place::HERE;
    m.out.solid(here, [x, 0.0, -3.0, 3.0, 40.0, 65.0], upper);
    m.out
        .solid(here, [x - 0.2, 40.0, -3.4, 3.4, 1.4, 65.4], CUT);
    m.out.solid(here, [x, 0.0, LOWER, 3.0, 40.0, 63.0], lower);
    let cap = [x - 0.2, 40.0, LOWER - 0.4, 3.4, 1.4, 63.4];
    m.out.solid(here, cap, CUT);
}

/// Boards, beams, a skylight along the corridor and hanging lamps.
pub fn roof(m: &mut Mason, colors: &Roof, wide: f32, day: bool, open: bool) {
    let across = wide + 6.0;
    for (z, deep) in [(-3.0, 65.0), (LOWER, DEPTH + 3.0 - LOWER)] {
        m.ceil([-3.0, 41.4, z, across, 1.0, deep], colors.ceiling);
    }
    let light = [-3.0, 42.0, 62.0, across, 0.4, 24.0];
    if open {
        m.clear(light, 0xcf_e9f5, 0.08);
    } else {
        m.lit(light, if day { 0xbf_e0f3 } else { 0x14_2040 });
    }
    for z in [60.6, LOWER - 1.0] {
        m.ceil([-3.0, 39.4, z, across, 2.6, 2.4], colors.rail);
    }
    let beams = (wide / 30.333).round();
    let mut at = 0.0;
    while at <= beams {
        let x = at * 30.333 - 1.2;
        m.ceil([x, 39.0, -3.0, 2.4, 2.4, DEPTH + 6.0], colors.beam);
        at += 1.0;
    }
    let mut x = 91.0;
    while x < wide {
        for z in [38.0, 74.0, 122.0] {
            m.ceil([x - 0.2, 33.0, z - 0.2, 0.4, 7.0, 0.4], colors.cord);
            m.ceil([x - 3.0, 31.0, z - 3.0, 6.0, 2.2, 6.0], colors.shade);
            m.lit([x - 2.0, 30.6, z - 2.0, 4.0, 0.6, 4.0], colors.bulb);
        }
        x += ROOM;
    }
}

pub fn bench(out: &mut Blocks, at: &Place, side: u32, top: u32) {
    out.solid(at, [-7.0, 0.0, 5.0, 14.0, 4.0, 7.0], side);
    out.solid(at, [-7.0, 4.0, 5.0, 14.0, 0.8, 7.0], top);
}
