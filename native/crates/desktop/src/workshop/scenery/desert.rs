//! Desert: dunes, mesas, cactus, a small oasis and a wind pump.

use super::{Land, Sky};
use crate::workshop::blocks::{chance, mix};
use crate::workshop::looks::steps;

fn dunes(land: &mut Land) {
    let gy = land.gy;
    let dunes = [
        (-240.0, -200.0, 520.0, 230.0, 62.0, 0.2),
        (320.0, -300.0, 620.0, 260.0, 84.0, -0.12),
        (760.0, -150.0, 460.0, 220.0, 66.0, 0.3),
        (-560.0, 60.0, 420.0, 220.0, 58.0, -0.3),
        (60.0, -520.0, 760.0, 300.0, 110.0, 0.08),
        (-420.0, -520.0, 560.0, 260.0, 92.0, 0.35),
        (900.0, -520.0, 640.0, 280.0, 104.0, -0.2),
        (-330.0, 330.0, 360.0, 170.0, 34.0, 0.5),
        (640.0, 230.0, 300.0, 150.0, 26.0, -0.4),
        (-760.0, -240.0, 520.0, 260.0, 80.0, 0.1),
        (1260.0, -80.0, 520.0, 260.0, 84.0, -0.1),
        (200.0, -820.0, 900.0, 300.0, 130.0, 0.0),
    ];
    for (x, z, long, wide, high, turn) in dunes {
        let sand = mix(0xd2_ad72, 0xbd_975c, chance(x));
        land.m.at([land.r(x), gy, z], [turn, 0.0, 0.0], |m| {
            let dune = [-long / 2.0, 0.0, -wide / 2.0, long, high, wide];
            m.pushed(dune, sand, [0.42, 0.04], [0.0, wide * 0.22]);
        });
    }
}

/// A flat-topped hill in bands of red rock.
fn mesa(land: &mut Land, [x, z, w, d, h]: [f32; 5]) {
    let (gy, x) = (land.gy, land.r(x));
    land.m.all(&[
        ([x, gy, z, w, h * 0.4, d], 0xb5_643c),
        (
            [
                x + w * 0.04,
                gy + h * 0.4,
                z + d * 0.04,
                w * 0.92,
                h * 0.12,
                d * 0.92,
            ],
            0xd0_8a58,
        ),
        (
            [
                x + w * 0.08,
                gy + h * 0.52,
                z + d * 0.08,
                w * 0.84,
                h * 0.34,
                d * 0.84,
            ],
            0xa8_552f,
        ),
        (
            [
                x + w * 0.06,
                gy + h * 0.86,
                z + d * 0.06,
                w * 0.88,
                h * 0.14,
                d * 0.88,
            ],
            0xc0_6a40,
        ),
        (
            [x - w * 0.1, gy, z + d * 0.3, w * 0.16, h * 0.22, d * 0.5],
            0xa8_552f,
        ),
        (
            [x + w * 0.96, gy, z + d * 0.2, w * 0.14, h * 0.3, d * 0.4],
            0xb5_643c,
        ),
    ]);
}

fn cactus(land: &mut Land, x: f32, z: f32, s: f32) {
    let (gy, x) = (land.gy, land.r(x));
    let (green, pale) = (0x4f_8a52, 0x5f_9a5e);
    let parts = [
        ([-2.0, 0.0, -2.0, 4.0, 26.0, 4.0], green),
        ([-8.0, 11.0, -1.4, 6.0, 2.8, 2.8], pale),
        ([-8.0, 11.0, -1.4, 2.8, 10.0, 2.8], pale),
        ([2.0, 15.0, -1.4, 6.0, 2.8, 2.8], pale),
        ([5.2, 15.0, -1.4, 2.8, 8.0, 2.8], pale),
        ([-1.0, 26.0, -1.0, 2.0, 1.4, 2.0], 0xf0_7a9a),
    ];
    for (part, paint) in parts {
        let [a, up, c, wide, high, deep] = part.map(|v: f32| v * s);
        land.m.b([x + a, gy + up, z + c, wide, high, deep], paint);
    }
}

/// Cactus and loose rocks near the building.
fn near(land: &mut Land) {
    let gy = land.gy;
    let all = [
        (-70.0, -60.0, 1.5),
        (120.0, -110.0, 1.1),
        (430.0, -70.0, 1.6),
        (470.0, 150.0, 1.2),
        (-110.0, 120.0, 1.3),
        (240.0, 230.0, 1.0),
        (-200.0, -180.0, 1.8),
        (600.0, -200.0, 1.5),
        (-40.0, 260.0, 0.9),
        (340.0, -180.0, 1.2),
    ];
    for (x, z, size) in all {
        cactus(land, x, z, size);
    }
    let rocks = [
        (-60.0, 40.0, 1.0),
        (440.0, 10.0, 1.3),
        (180.0, -60.0, 0.8),
        (400.0, 220.0, 1.0),
        (-150.0, 230.0, 1.2),
        (80.0, 220.0, 0.7),
    ];
    for (x, z, s) in rocks {
        let x = land.r(x);
        land.m.b([x, gy, z, 14.0 * s, 7.0 * s, 11.0 * s], 0xb0_8a66);
        let small = [x + 8.0 * s, gy, z + 6.0 * s, 9.0 * s, 4.4 * s, 8.0 * s];
        land.m.b(small, 0x9a_765a);
    }
}

fn oasis(land: &mut Land) {
    let gy = land.gy;
    land.m.b([-310.0, gy, 140.0, 140.0, 0.25, 104.0], 0xc9_d08a);
    land.m
        .b([-300.0, gy + 0.06, 150.0, 120.0, 0.3, 84.0], 0x4f_b0c0);
    land.palm(-316.0, 170.0, 40.0);
    land.palm(-180.0, 236.0, 34.0);
    land.palm(-290.0, 246.0, 28.0);
    for i in steps(7) {
        let x = -306.0 + chance(i * 3.0) * 150.0;
        let z = 138.0 + i % 2.0 * 98.0 + chance(i) * 6.0;
        land.m
            .b([x, gy, z, 5.0, 3.0 + chance(i * 7.0) * 3.0, 4.0], 0x6f_aa52);
    }
}

/// A wind pump on four legs.
fn wind_pump(land: &mut Land) {
    let (x, z, gy) = (500.0 + land.more(), -110.0, land.gy);
    for (a, c) in [(-9.0, -9.0), (9.0, -9.0), (-9.0, 9.0), (9.0, 9.0)] {
        let lean = [0.0, -0.12_f32.copysign(c), 0.12_f32.copysign(a)];
        land.m.at([x + a, gy, z + c], lean, |m| {
            m.b([-0.9, 0.0, -0.9, 1.8, 74.0, 1.8], 0x8a_7a66);
        });
    }
    for y in [18.0, 40.0, 60.0] {
        let (in_, wide) = (y * 0.09, 16.0 - y * 0.18);
        land.m.b(
            [x - 8.0 + in_, gy + y, z - 8.0 + in_, wide, 1.2, wide],
            0x7a_6a58,
        );
    }
    land.m
        .b([x - 2.0, gy + 72.0, z - 2.0, 4.0, 4.0, 12.0], 0x6b_747d);
    for i in steps(8) {
        land.m
            .at([x, gy + 74.0, z + 10.4], [0.0, 0.0, i * 0.785], |m| {
                m.b([-1.6, 3.0, 0.0, 3.2, 15.0, 0.6], 0xc9_ced3);
            });
    }
    land.m
        .b([x - 0.6, gy + 73.4, z - 22.0, 1.2, 1.2, 20.0], 0x6b_747d);
    land.m
        .b([x - 0.4, gy + 69.0, z - 26.0, 0.8, 10.0, 8.0], 0xc8_443a);
}

pub fn build(land: &mut Land) -> Sky {
    let gy = land.gy;
    land.ground(0xc7_a268);
    dunes(land);
    for at in [
        [-420.0, -700.0, 260.0, 170.0, 210.0],
        [260.0, -900.0, 380.0, 200.0, 280.0],
        [860.0, -640.0, 220.0, 160.0, 190.0],
        [-900.0, -560.0, 200.0, 150.0, 160.0],
    ] {
        mesa(land, at);
    }
    land.m.b([-60.0, gy, -640.0, 34.0, 150.0, 34.0], 0xa8_552f);
    land.m
        .b([-52.0, gy + 150.0, -632.0, 18.0, 30.0, 18.0], 0xc0_6a40);
    near(land);
    oasis(land);
    wind_pump(land);
    if land.day {
        Sky {
            orb: Some(0xff_f2c0),
            ..Sky::new(0x5f_a6e6, 0xf2_dcb0, 0xe8_cfa0)
        }
    } else {
        Sky::night(0x0e_1230, 0x4a_3a5a, 0x3a_3048)
    }
}
