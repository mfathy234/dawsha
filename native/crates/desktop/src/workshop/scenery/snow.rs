//! Snowy hills: white mounds, pines, a cabin with a lit window, a snowman and slow snowfall.

use super::{Land, Motion, Sky};
use crate::workshop::blocks::chance;
use crate::workshop::looks::steps;

const SNOW: u32 = 0xf4_f7fb;
const BARK: u32 = 0x6b_4c33;
const LOG: u32 = 0x5a_3f2a;
const FLAKES: u16 = 300;

fn hills(land: &mut Land) {
    let gy = land.gy;
    let hills = [
        (-230.0, -430.0, 270.0, 150.0, 6, 0.3),
        (200.0, -600.0, 360.0, 240.0, 7, 0.1),
        (590.0, -430.0, 290.0, 170.0, 6, 0.5),
        (980.0, -760.0, 400.0, 270.0, 7, 0.2),
        (-680.0, -640.0, 380.0, 250.0, 7, 0.6),
        (-460.0, -40.0, 200.0, 84.0, 5, 0.2),
        (800.0, -110.0, 220.0, 96.0, 5, 0.4),
        (-340.0, 360.0, 170.0, 46.0, 4, 0.1),
    ];
    for (x, z, reach, high, count, turn) in hills {
        let white = |i: f32| if i % 2.0 > 0.5 { 0xdb_e3ee } else { 0xc9_d4e2 };
        land.mound([land.r(x), gy, z], (reach, high, count), turn, white);
    }
    for (x, z) in [(150.0, -560.0), (640.0, -400.0), (-200.0, -400.0)] {
        let x = land.r(x);
        land.m
            .b([x, gy + 60.0, z + 40.0, 40.0, 26.0, 30.0], 0x7a_7f8a);
        land.m
            .b([x + 24.0, gy + 74.0, z + 52.0, 26.0, 18.0, 22.0], 0x6a_6f7a);
    }
}

/// A frozen pond, and a cleared path from the door between two fences.
fn pond_and_path(land: &mut Land) {
    let (gy, more) = (land.gy, land.more());
    land.m
        .b([-260.0, gy + 0.05, 190.0, 160.0, 0.3, 96.0], 0xbf_dcea);
    land.m
        .b([-240.0, gy + 0.36, 214.0, 60.0, 0.06, 3.0], 0xe4_f1f8);
    land.m
        .b([-190.0, gy + 0.36, 250.0, 74.0, 0.06, 3.0], 0xe4_f1f8);
    land.m
        .b([372.0 + more, gy + 0.04, 64.0, 400.0, 0.3, 20.0], 0xdf_e6ee);
    for i in steps(9) {
        let x = 392.0 + more + i * 44.0;
        land.m.b([x, gy, 60.0, 2.0, 8.0, 2.0], BARK);
        land.m.b([x, gy, 86.0, 2.0, 8.0, 2.0], BARK);
        land.m.b([x - 0.4, gy + 8.0, 59.6, 2.8, 1.2, 2.8], SNOW);
    }
    land.m
        .b([392.0 + more, gy + 5.0, 60.6, 354.0, 1.0, 0.8], 0x7e_5c3c);
    land.m
        .b([392.0 + more, gy + 5.0, 86.6, 354.0, 1.0, 0.8], 0x7e_5c3c);
}

fn pines(land: &mut Land) {
    let woods = [
        (-120.0, -110.0, 7),
        (90.0, -150.0, 6),
        (330.0, -120.0, 7),
        (520.0, -40.0, 5),
        (-170.0, 60.0, 5),
        (-90.0, 250.0, 4),
        (560.0, 130.0, 3),
        (250.0, -260.0, 6),
        (-330.0, -250.0, 6),
        (700.0, -240.0, 5),
    ];
    let mut n = 3.0;
    for (x, z, count) in woods {
        for _ in 0..count {
            let at = land.r(x) + (chance(n) - 0.5) * 150.0;
            let back = z + (chance(n * 1.9) - 0.5) * 110.0;
            land.pine(at, back, 1.6 + chance(n * 2.7) * 1.6, true);
            n += 1.0;
        }
    }
}

/// A cabin with snow on its roof and a lit window.
fn cabin(land: &mut Land) {
    let (x, z, gy) = (-176.0, -70.0, land.gy);
    land.m.b([x, gy, z, 56.0, 22.0, 40.0], BARK);
    for i in steps(4) {
        land.m
            .b([x - 0.4, gy + 3.0 + i * 5.0, z + 40.0, 56.8, 0.8, 0.5], LOG);
    }
    land.m
        .at([x + 28.0, gy + 38.0, z - 3.0], [0.0, 0.0, 0.62], |m| {
            m.b([-36.0, 0.0, 0.0, 36.0, 3.0, 46.0], SNOW);
        });
    land.m
        .at([x + 28.0, gy + 38.0, z - 3.0], [0.0, 0.0, -0.62], |m| {
            m.b([0.0, 0.0, 0.0, 36.0, 3.0, 46.0], SNOW);
        });
    land.m
        .tp([x, gy + 22.0, z, 56.0, 17.0, 40.0], 0x7e_5c3c, [0.0, 1.0]);
    land.m
        .b([x + 40.0, gy + 26.0, z + 8.0, 7.0, 20.0, 7.0], 0x7a_4a3a);
    land.m
        .b([x + 39.0, gy + 46.0, z + 7.0, 9.0, 2.0, 9.0], SNOW);
    land.m
        .b([x + 8.0, gy, z + 40.0, 11.0, 16.0, 0.6], 0x8a_5a3a);
    land.m
        .lit([x + 30.0, gy + 8.0, z + 40.0, 13.0, 9.0, 0.5], 0xff_d98a);
    land.m.b([x + 36.0, gy + 8.0, z + 40.3, 1.0, 9.0, 0.4], LOG);
    land.glow([x + 36.0, gy + 12.0, z + 44.0], 22.0, 0xff_c878, (0.2, 0.7));
}

fn snowman(land: &mut Land) {
    let (x, z, gy) = (-44.0, 196.0, land.gy);
    land.m.all(&[
        ([x - 7.0, gy, z - 7.0, 14.0, 11.0, 14.0], SNOW),
        ([x - 5.0, gy + 11.0, z - 5.0, 10.0, 8.0, 10.0], SNOW),
        ([x - 3.6, gy + 19.0, z - 3.6, 7.2, 6.4, 7.2], SNOW),
        ([x - 0.6, gy + 21.6, z + 3.6, 1.2, 1.2, 3.4], 0xf0_8a2a),
        ([x - 2.4, gy + 23.4, z + 3.6, 1.0, 1.0, 0.3], 0x1a_1a1a),
        ([x + 1.4, gy + 23.4, z + 3.6, 1.0, 1.0, 0.3], 0x1a_1a1a),
        ([x - 4.6, gy + 25.4, z - 4.6, 9.2, 1.0, 9.2], 0x2b_2d33),
        ([x - 3.0, gy + 26.4, z - 3.0, 6.0, 5.0, 6.0], 0x2b_2d33),
        ([x - 5.4, gy + 17.6, z - 5.4, 10.8, 1.6, 10.8], 0xc8_443a),
    ]);
}

/// Flakes that fall round the building, never through it.
fn snowfall(land: &mut Land) {
    let (gy, more) = (land.gy, land.more());
    for i in (0..FLAKES).map(f32::from) {
        let x = -180.0 + chance(i * 1.31) * (720.0 + more);
        let z = -280.0 + chance(i * 2.77) * 640.0;
        let size = 1.2 + chance(i * 0.7) * 1.2;
        let near = (x - land.wide / 2.0).hypot(z - 74.0) < 350.0 + more.max(0.0) / 2.0;
        if land.outside(x, z) && near {
            let flake = [x, gy + 262.0, z, size, size, size];
            land.moving(Motion::Falls, chance(i * 5.3), |m| m.b(flake, 0xff_ffff));
        }
    }
}

pub fn build(land: &mut Land) -> Sky {
    land.ground(0xd3_dce8);
    hills(land);
    pond_and_path(land);
    pines(land);
    cabin(land);
    snowman(land);
    snowfall(land);
    if land.day {
        Sky::new(0xa9_c2dc, 0xe9_eff5, 0xe2_e9f1)
    } else {
        Sky::night(0x0c_1630, 0x2c_3d5e, 0x26_344f)
    }
}
