//! City: towers all round with windows lit at night, a road with cars, street lamps and a few trees.

use super::{Land, Motion, Sky};
use crate::workshop::blocks::{chance, mix};
use crate::workshop::looks::{pick, steps};

const WINDOWS: [u32; 4] = [0xff_d98a, 0xff_e9b8, 0xbf_e0ff, 0xff_c46a];
const BY_DAY: [u32; 3] = [0x7f_9fb8, 0xa8_c4d8, 0x8f_b0c8];
const WALLS: [u32; 6] = [
    0x2a_3042, 0x34_3a4e, 0x3a_3340, 0x2f_3a44, 0x40_424e, 0x2c_3440,
];
const POST: u32 = 0x2b_2d33;

/// One tower: its near left corner, its width, depth and height, and its number.
struct Tower {
    x: f32,
    z: f32,
    w: f32,
    d: f32,
    h: f32,
    seed: f32,
    /// Under this height it is hidden by the towers before it, so it gets no windows there; and none at its
    /// side when it stands behind others.
    hidden: f32,
}

/// A colour in the haze of the day, or as it is by night.
fn tone(day: bool, color: u32) -> u32 {
    if day {
        mix(color, 0xaa_b4c2, 0.5)
    } else {
        color
    }
}

fn pane(day: bool, k: f32) -> u32 {
    if day {
        pick(BY_DAY, (k * 30.0).floor())
    } else {
        pick(WINDOWS, (k * 40.0).floor())
    }
}

fn tower(land: &mut Land, t: &Tower) {
    let gy = land.gy;
    let wall = tone(land.day, pick(WALLS, (t.seed * 7.0).floor()));
    land.m.b([t.x, gy, t.z, t.w, t.h, t.d], wall);
    let cap = chance(t.seed * 3.3);
    if cap > 0.55 {
        let top = [
            t.x + t.w * 0.2,
            gy + t.h,
            t.z + t.d * 0.2,
            t.w * 0.6,
            8.0 + cap * 16.0,
            t.d * 0.6,
        ];
        land.m.b(top, mix(wall, 0, 0.15));
    } else if cap > 0.3 {
        let (x, z, high) = (t.x + t.w * 0.45, t.z + t.d * 0.45, 22.0 + cap * 40.0);
        land.m.b([x, gy + t.h, z, 1.6, high, 1.6], 0x8b_949e);
        if !land.day {
            let light = [x - 0.6, gy + t.h + high, z - 0.6, 2.8, 2.8, 2.8];
            land.moving(Motion::Blinks, cap, |m| m.lit(light, 0xff_5a4a));
        }
    }
    let rim = [
        t.x - 1.0,
        gy + t.h - 2.0,
        t.z - 1.0,
        t.w + 2.0,
        2.0,
        t.d + 2.0,
    ];
    land.m.b(rim, mix(wall, 0xff_ffff, 0.08));
    windows(land, t);
}

/// The windows of the front, and of the side that looks at the building.
fn windows(land: &mut Land, t: &Tower) {
    let day = land.day;
    let share = if day { 0.7 } else { 0.4 };
    let count = |long: f32| ((long - 5.0) / 8.5).floor().max(0.0) as u8;
    let rows = ((t.h - 12.0) / 12.5).floor().max(0.0) as u8;
    let side = if t.x + t.w / 2.0 < land.wide / 2.0 {
        t.x + t.w
    } else {
        t.x - 0.4
    };
    for r in steps(rows).filter(|r| 9.0 + r * 12.5 >= t.hidden) {
        let up = land.gy + 9.0 + r * 12.5;
        for c in steps(count(t.w)) {
            let k = chance(t.seed + r * 13.7 + c * 3.1);
            let size = [t.x + 3.4 + c * 8.5, up, t.z + t.d, 5.0, 7.0, 0.4];
            if !day && k < 0.05 {
                land.moving(Motion::Blinks, k * 17.0, |m| m.lit(size, pane(day, k)));
            } else if k < share {
                land.m.lit(size, pane(day, k));
            }
        }
        for c in steps(count(t.d)).filter(|_| t.hidden == 0.0) {
            let k = chance(t.seed * 1.7 + r * 5.3 + c * 9.1);
            if k < share {
                let size = [side, up, t.z + 3.4 + c * 8.5, 0.4, 7.0, 5.0];
                land.m.lit(size, pane(day, k));
            }
        }
    }
}

/// A row of towers behind the building: from where to where, how far back, and how large.
struct Row {
    from: f32,
    to: f32,
    gap: (f32, f32),
    back: (f32, f32),
    wide: (f32, f32),
    deep: (f32, f32),
    high: (f32, f32),
    hidden: f32,
}

fn row(land: &mut Land, row: &Row, n: &mut f32) {
    let mut x = row.from;
    while x < row.to + land.more() {
        let seed = *n;
        tower(
            land,
            &Tower {
                x,
                z: row.back.0 - chance(seed * 1.3) * row.back.1,
                w: row.wide.0 + chance(seed * 2.1) * row.wide.1,
                d: row.deep.0 + chance(seed * 0.7) * row.deep.1,
                h: row.high.0 + chance(seed * 3.7) * row.high.1,
                seed,
                hidden: row.hidden,
            },
        );
        *n += 1.0;
        x += row.gap.0 + chance(*n) * row.gap.1;
    }
}

/// One tower that stands alone: where, how wide and deep, and its least height and how much more it may have.
fn alone(land: &mut Land, n: &mut f32, at: (f32, f32), size: (f32, f32), high: (f32, f32)) {
    let t = Tower {
        x: at.0,
        z: at.1,
        w: size.0,
        d: size.1,
        h: high.0 + chance(*n * 3.7) * high.1,
        seed: *n,
        hidden: 0.0,
    };
    tower(land, &t);
    *n += 1.0;
}

/// The towers to the left and to the right of the building.
fn beside(land: &mut Land, n: &mut f32) {
    for z in [-70.0, 8.0, 86.0, 164.0] {
        let x = -210.0 - chance(*n) * 30.0;
        alone(land, n, (x, z), (52.0, 56.0), (70.0, 90.0));
        alone(land, n, (-330.0, z + 20.0), (60.0, 60.0), (150.0, 120.0));
    }
    let right = land.more();
    for z in [-80.0, -6.0] {
        let x = 520.0 + chance(*n) * 20.0 + right;
        alone(land, n, (x, z), (54.0, 54.0), (60.0, 60.0));
    }
    alone(land, n, (640.0 + right, -70.0), (70.0, 70.0), (190.0, 0.0));
}

/// The square the building stands on and the road before it.
fn streets(land: &mut Land) {
    let (gy, day, more) = (land.gy, land.day, land.more());
    land.ground(if day { 0x6a_6e78 } else { 0x2a_2d36 });
    let square = [-80.0, gy, -70.0, land.wide + 160.0, 0.5, 300.0];
    land.m.b(square, if day { 0x8a_8e98 } else { 0x41_454f });
    for i in steps(((land.wide + 160.0) / 37.4).round() as u8) {
        for r in steps(7) {
            let slab = [
                -78.0 + i * 37.4,
                gy + 0.5,
                -68.0 + r * 42.6,
                36.6,
                0.1,
                41.8,
            ];
            land.m
                .b(slab, tone(day, pick([0x45_4953, 0x4a_4e58], i + r)));
        }
    }
    let road = [-900.0, gy, 250.0, 2200.0 + more, 0.3, 70.0];
    land.m.b(road, if day { 0x4a_4d55 } else { 0x1f_2127 });
    for i in steps(((2200.0 + more) / 64.0).floor() as u8) {
        land.m.b(
            [-880.0 + i * 64.0, gy + 0.3, 283.0, 30.0, 0.1, 2.4],
            0xd8_d2b8,
        );
    }
    let kerb = [-900.0, gy, 244.0, 2200.0 + more, 1.2, 6.0];
    land.m.b(kerb, tone(day, 0x5a_5e68));
}

/// Street lamps, cars on the road and trees.
fn street_life(land: &mut Land) {
    let (gy, day) = (land.gy, land.day);
    for (x, z) in [(-52.0, 196.0), (424.0, 196.0), (430.0, 40.0), (-52.0, 20.0)] {
        let x = land.r(x);
        land.m.b([x - 0.8, gy, z - 0.8, 1.6, 44.0, 1.6], POST);
        land.m.b([x - 0.8, gy + 43.0, z - 9.0, 1.6, 1.4, 9.0], POST);
        land.m
            .lit([x - 2.0, gy + 41.6, z - 11.0, 4.0, 1.4, 4.0], 0xff_e2ae);
        land.glow([x, gy + 41.0, z - 9.0], 16.0, 0xff_c878, (0.15, 0.6));
    }
    for x in [-52.0, 424.0] {
        land.night_lamp([land.r(x), gy + 40.0, 187.0], 0xff_c878, 1.4, 140.0);
    }
    for (x, paint) in [(-120.0, 0xc8_443a), (90.0, 0xe9_e6df), (300.0, 0x3f_6fb0)] {
        let x = land.r(x);
        land.m
            .b([x, gy + 2.0, 262.0, 34.0, 7.0, 15.0], tone(day, paint));
        let roof = tone(day, mix(paint, 0x1a_1a22, 0.5));
        land.m.b([x + 7.0, gy + 9.0, 263.5, 18.0, 6.0, 12.0], roof);
        for z in [264.0, 272.0] {
            land.m
                .lit([x + 33.8, gy + 5.0, z, 0.4, 2.0, 3.0], 0xff_f0c0);
            land.m.lit([x - 0.2, gy + 5.0, z, 0.4, 2.0, 3.0], 0xff_5a4a);
        }
        for (wx, wz) in [(4.0, 261.4), (24.0, 261.4), (4.0, 275.6), (24.0, 275.6)] {
            land.m.b([x + wx, gy, wz, 6.0, 4.0, 2.0], 0x15_161a);
        }
    }
    let trees = [
        (-56.0, -40.0),
        (-56.0, 60.0),
        (-56.0, 150.0),
        (420.0, 150.0),
        (230.0, 214.0),
        (60.0, 214.0),
    ];
    for (x, z) in trees {
        let x = land.r(x);
        land.m.b([x - 1.4, gy, z - 1.4, 2.8, 10.0, 2.8], 0x5a_4030);
        land.m.b(
            [x - 7.0, gy + 9.0, z - 7.0, 14.0, 10.0, 14.0],
            tone(day, 0x3f_7a4a),
        );
        land.m.b(
            [x - 5.0, gy + 18.0, z - 5.0, 10.0, 7.0, 10.0],
            tone(day, 0x4f_8a55),
        );
    }
}

pub fn build(land: &mut Land) -> Sky {
    streets(land);
    let mut n = 1.0;
    let rows = [
        Row {
            from: -330.0,
            to: 700.0,
            gap: (70.0, 26.0),
            back: (-150.0, 40.0),
            wide: (44.0, 26.0),
            deep: (46.0, 20.0),
            high: (90.0, 130.0),
            hidden: 0.0,
        },
        Row {
            from: -520.0,
            to: 900.0,
            gap: (92.0, 30.0),
            back: (-300.0, 60.0),
            wide: (60.0, 30.0),
            deep: (60.0, 0.0),
            high: (170.0, 220.0),
            hidden: 60.0,
        },
        Row {
            from: -900.0,
            to: 1300.0,
            gap: (130.0, 50.0),
            back: (-520.0, 120.0),
            wide: (80.0, 40.0),
            deep: (70.0, 0.0),
            high: (240.0, 300.0),
            hidden: 150.0,
        },
    ];
    for one in &rows {
        row(land, one, &mut n);
    }
    beside(land, &mut n);
    street_life(land);
    if land.day {
        Sky::new(0x6f_a8e0, 0xd4_e2ee, 0xc4_d2de)
    } else {
        Sky::night(0x0a_0f24, 0x2c_2a4c, 0x1e_1f36)
    }
}
