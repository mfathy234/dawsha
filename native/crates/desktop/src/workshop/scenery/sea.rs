//! Sea: small waves, a pier from the door with a boat tied to it, a lighthouse and a sail far out.

use super::{Land, Motion, Sky};
use crate::workshop::blocks::chance;
use crate::workshop::looks::{pick, steps};
use crate::workshop::math::V3;
use std::f32::consts::PI;

const ROCK: u32 = 0x6a_6560;
const PALE_ROCK: u32 = 0x77_726c;
const WHITE: u32 = 0xf4_f1ea;
const RED: u32 = 0xc8_443a;
const ROPE: u32 = 0xe9_e2d0;
const IRON: u32 = 0x3a_3d42;
const WAVES: u8 = 170;

/// The water, the rock the building stands on and a few more round it.
fn rocks(land: &mut Land, water: f32) {
    let gy = land.gy;
    land.m.b(
        [-4200.0, water - 10.0, -4200.0, 8400.0, 10.0, 8400.0],
        0x2f_8fb8,
    );
    let isle = [-34.0, gy - 17.0, -34.0, land.wide + 68.0, 17.0, 220.0];
    land.m.tp(isle, PALE_ROCK, [0.95, 0.93]);
    let more = [
        (-70.0, 30.0, 1.2),
        (400.0, 170.0, 1.0),
        (-60.0, 170.0, 0.8),
        (150.0, -62.0, 1.0),
        (330.0, 196.0, 0.7),
    ];
    for (x, z, s) in more {
        let x = land.r(x);
        let rock = [x, water - 2.0, z, 22.0 * s, 10.0 * s, 18.0 * s];
        land.m.tp(rock, ROCK, [0.6, 0.6]);
        let beside = [
            x + 12.0 * s,
            water - 2.0,
            z + 10.0 * s,
            14.0 * s,
            5.0 * s,
            12.0 * s,
        ];
        land.m.b(beside, 0x7d_7872);
    }
}

fn waves(land: &mut Land, water: f32) {
    let more = land.more();
    for i in steps(WAVES) {
        let x = -640.0 + chance(i * 1.37) * (1700.0 + more);
        let z = -760.0 + chance(i * 2.91) * 1320.0;
        let long = 9.0 + chance(i * 0.83) * 14.0;
        if x < -100.0 || x > land.wide + 106.0 || !(-96.0..=250.0).contains(&z) {
            let foam = [x, water - 0.5, z, long, 0.7, 2.4];
            land.moving(Motion::Bobs, chance(i * 4.7), |m| m.b(foam, 0xe4_f4fa));
        }
    }
}

/// The pier from the door, with a lamp at its end. Gives where it starts and how high it lies.
fn pier(land: &mut Land, water: f32) -> (f32, f32) {
    let gy = land.gy;
    let count = if gy > -20.0 { (-gy / 3.0).ceil() } else { 0.0 };
    for i in steps(count as u8) {
        let down = -(i + 1.0) * (-gy - 1.0) / count - 1.2;
        let step = [land.wide + 6.0 + i * 5.0, down, 65.0, 5.0, 1.2, 18.0];
        land.m.b(step, 0xa8_8a5c);
    }
    let (from, top) = (land.wide + 8.0 + count * 5.0, gy + 1.0);
    for i in steps(18) {
        let plank = [from + i * 10.0, top - 1.4, 64.0, 9.6, 1.4, 20.0];
        land.m.b(plank, pick([0xa8_8a5c, 0xb8_9a6a], i));
    }
    for i in steps(5) {
        for z in [62.4, 82.6] {
            let pile = [
                from + 6.0 + i * 42.0,
                water - 10.0,
                z,
                3.0,
                top - water + 14.0,
                3.0,
            ];
            land.m.b(pile, 0x6b_5236);
            land.m.b(
                [from + 5.6 + i * 42.0, top + 4.0, z - 0.4, 3.8, 1.0, 3.8],
                ROPE,
            );
        }
    }
    land.m
        .b([from + 6.0, top + 2.4, 63.4, 171.0, 0.8, 0.8], ROPE);
    let end = from + 176.0;
    land.m.b([end - 1.0, top, 82.4, 2.0, 30.0, 2.0], IRON);
    land.m.b([end - 1.0, top + 29.0, 74.0, 2.0, 1.4, 9.0], IRON);
    land.m
        .lit([end - 2.4, top + 25.0, 72.0, 4.8, 4.0, 4.8], 0xff_e2ae);
    land.glow([end, top + 27.0, 74.4], 20.0, 0xff_c878, (0.2, 0.7));
    land.night_lamp([end, top + 26.0, 70.0], 0xff_c878, 1.3, 120.0);
    (from, top)
}

/// A rowing boat tied to the pier, and a buoy.
fn afloat(land: &mut Land, water: f32, (from, top): (f32, f32)) {
    land.moving(Motion::Bobs, 0.2, |m| {
        m.at([from + 120.0, water + 3.4, 104.0], [0.1, 0.0, PI], |m| {
            m.tp([-13.0, 0.0, -5.0, 26.0, 4.4, 10.0], RED, [0.8, 0.6]);
        });
        m.b([from + 110.0, water + 2.6, 100.4, 3.0, 0.8, 7.2], ROPE);
        m.b([from + 124.0, water + 2.6, 100.4, 3.0, 0.8, 7.2], ROPE);
        m.b(
            [from + 108.0, water + 0.6, 100.0, 24.0, 2.4, 8.0],
            0x7a_2f2a,
        );
    });
    let line = [from + 118.0, water + 1.0, 90.0, 0.6, top - water + 2.0, 0.6];
    land.m.b(line, ROPE);
    let x = land.r(250.0);
    land.moving(Motion::Bobs, 0.6, |m| {
        m.tp(
            [x, water - 1.0, 300.0, 9.0, 9.0, 9.0],
            0xe8_5a4a,
            [0.5, 0.5],
        );
        m.b([x + 2.4, water + 8.0, 302.4, 4.2, 3.0, 4.2], WHITE);
        m.lit([x + 3.4, water + 11.0, 303.4, 2.2, 2.2, 2.2], 0xff_d27a);
    });
}

/// A lighthouse on its rock.
fn lighthouse(land: &mut Land, water: f32) {
    let (x, z) = (-170.0, -215.0);
    let rock = [x - 90.0, water - 4.0, z - 70.0, 180.0, 26.0, 140.0];
    land.m.tp(rock, ROCK, [0.66, 0.66]);
    let ledge = [x - 40.0, water + 22.0, z - 30.0, 80.0, 12.0, 60.0];
    land.m.tp(ledge, PALE_ROCK, [0.7, 0.7]);
    let y = water + 34.0;
    let bands = [
        (15.0, 0.0, 34.0, WHITE),
        (12.9, 34.0, 30.0, RED),
        (11.1, 64.0, 26.0, WHITE),
    ];
    for (half, up, high, paint) in bands {
        let band = [x - half, y + up, z - half, half * 2.0, high, half * 2.0];
        land.m.tp(band, paint, [0.86, 0.86]);
    }
    land.m
        .b([x - 13.0, y + 90.0, z - 13.0, 26.0, 2.4, 26.0], IRON);
    land.m
        .lit([x - 7.0, y + 92.4, z - 7.0, 14.0, 12.0, 14.0], 0xff_f0b0);
    let cap = [x - 10.0, y + 104.4, z - 10.0, 20.0, 10.0, 20.0];
    land.m.tp(cap, RED, [0.1, 0.1]);
    land.m.b([x - 4.0, y, z + 14.0, 8.0, 13.0, 1.4], 0x7a_2f2a);
    land.glow([x, y + 98.0, z], 70.0, 0xff_f0b0, (0.15, 0.7));
}

/// A sailing boat far out, and clouds by day.
fn far_out(land: &mut Land, water: f32) {
    let [x, y, z]: V3 = [-900.0, water, -640.0];
    land.moving(Motion::Drifts, 0.55, |m| {
        m.at([x, y + 4.0, z], [0.0, 0.0, PI], |m| {
            m.tp([-26.0, 0.0, -8.0, 52.0, 8.0, 16.0], WHITE, [0.8, 0.6]);
        });
        m.b([x - 1.0, y + 4.0, z - 1.0, 2.0, 64.0, 2.0], 0x8a_6a48);
        let sail = [x + 2.0, y + 10.0, z - 0.4, 30.0, 54.0, 0.8];
        m.pushed(sail, WHITE, [0.0, 1.0], [-15.0, 0.0]);
        let jib = [x - 22.0, y + 10.0, z - 0.4, 20.0, 40.0, 0.8];
        m.pushed(jib, 0xf2_b84b, [0.0, 1.0], [10.0, 0.0]);
    });
    if land.day {
        let gy = land.gy;
        land.cloud([-700.0, gy + 300.0, -1300.0], 3.4, 0.1);
        land.cloud([-900.0, gy + 380.0, -1700.0], 4.4, 0.5);
        land.cloud([-800.0, gy + 260.0, -1000.0], 2.6, 0.8);
        land.cloud([-860.0, gy + 420.0, -2100.0], 5.0, 0.3);
    }
}

pub fn build(land: &mut Land) -> Sky {
    let water = land.gy - 7.0;
    rocks(land, water);
    waves(land, water);
    let pier = pier(land, water);
    afloat(land, water, pier);
    lighthouse(land, water);
    far_out(land, water);
    if land.day {
        Sky::new(0x5f_b0ea, 0xd4_eef8, 0xb4_dcee)
    } else {
        Sky::night(0x08_1226, 0x1f_3a60, 0x18_304f)
    }
}
