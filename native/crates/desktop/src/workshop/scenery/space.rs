//! Space: stars all round, a ringed planet, a moon, drifting rocks and a probe.

use super::{Land, Motion, Sky};
use crate::workshop::looks::{pick, steps, Mason};
use crate::workshop::math::V3;
use std::f32::consts::PI;

const BANDS: [u32; 9] = [
    0x3f_7fb8, 0x4f_9ac8, 0x7f_c0d8, 0x3f_8fa8, 0x2f_6f9a, 0x5f_b0c8, 0x8f_d0d8, 0x3f_7fb8,
    0x2f_5f8a,
];
const DUST: [u32; 4] = [0xc9_b89a, 0xb8_a688, 0xd4_c4a6, 0xa8_9678];

/// A ball in slices: its middle, its radius, how many slices, and the colour of each by its share of the way up.
fn ball(m: &mut Mason, [x, y, z]: V3, reach: f32, slices: u8, color: impl Fn(f32) -> u32) {
    let thick = 2.0 * reach / f32::from(slices);
    for i in steps(slices) {
        let low = -reach + thick * i;
        let middle = low + thick / 2.0;
        let r = (reach * reach - middle * middle).max(0.0).sqrt();
        let paint = color(i / f32::from(slices));
        m.sunny(
            [x - r, y + low, z - r * 0.41, 2.0 * r, thick, r * 0.82],
            paint,
        );
        m.sunny(
            [x - r * 0.41, y + low, z - r, r * 0.82, thick, 2.0 * r],
            paint,
        );
        m.sunny(
            [
                x - r * 0.71,
                y + low,
                z - r * 0.71,
                r * 1.42,
                thick,
                r * 1.42,
            ],
            paint,
        );
    }
}

/// The planet with its rings, and the moon with its craters.
fn bodies(m: &mut Mason) {
    let planet = [-930.0, -300.0, -1000.0];
    ball(m, planet, 210.0, 20, |part| {
        pick(BANDS, (part * 9.0).floor())
    });
    m.at(planet, [0.0, 0.42, 0.2], |m| {
        for i in steps(18) {
            m.at([0.0; 3], [i * PI / 9.0, 0.0, 0.0], |m| {
                m.sunny([280.0, -2.0, -66.0, 90.0, 4.0, 132.0], 0xd8_c8a0);
                m.sunny([384.0, -1.5, -74.0, 36.0, 3.0, 148.0], 0xb8_a888);
            });
        }
    });
    let moon = [330.0, 170.0, -1560.0];
    ball(m, moon, 150.0, 16, |part| pick(DUST, (part * 13.0).floor()));
    for (along, up, wide) in [(-60.0, 30.0, 40.0), (40.0, -50.0, 30.0), (70.0, 60.0, 26.0)] {
        let half = wide / 2.0;
        let crater = [
            330.0 + along - half,
            170.0 + up - half,
            -1560.0 + 128.0,
            wide,
            wide,
            16.0,
        ];
        m.sunny(crater, 0x9a_8a70);
    }
}

/// A rock that tumbles nowhere: three lumps, turned by its place.
fn rock(m: &mut Mason, at: V3, s: f32) {
    let seed = at[0] * 0.013 + at[2] * 0.007;
    m.at(at, [seed, seed * 0.7, seed * 1.3], |m| {
        m.sunny(
            [-s, -s * 0.7, -s * 0.8, 2.0 * s, 1.4 * s, 1.6 * s],
            0x6a_625c,
        );
        m.sunny(
            [-s * 0.2, -s * 0.2, -s * 0.3, 1.5 * s, 1.2 * s, 1.3 * s],
            0x7d_746c,
        );
        m.sunny(
            [-s * 1.3, -s * 0.3, -s * 0.2, 1.2 * s, 0.9 * s, 0.9 * s],
            0x5a_534e,
        );
    });
}

fn probe(m: &mut Mason) {
    let (x, y, z) = (-900.0, 120.0, -430.0);
    m.sunny([x - 8.0, y - 5.0, z - 5.0, 16.0, 10.0, 10.0], 0xd3_d9df);
    m.sunny([x - 40.0, y - 1.0, z - 7.0, 30.0, 1.2, 14.0], 0x1d_3f7a);
    m.sunny([x + 10.0, y - 1.0, z - 7.0, 30.0, 1.2, 14.0], 0x1d_3f7a);
    m.sunny([x - 1.0, y + 5.0, z - 1.0, 2.0, 8.0, 2.0], 0x8b_949e);
    m.lit([x - 1.6, y + 13.0, z - 1.6, 3.2, 3.2, 3.2], 0xff_5a4a);
    m.tp(
        [x - 5.0, y - 11.0, z - 5.0, 10.0, 6.0, 10.0],
        0x8b_949e,
        [0.3, 0.3],
    );
}

pub fn build(land: &mut Land) -> Sky {
    bodies(&mut land.m);
    let rocks = [
        (-180.0, 40.0, -260.0, 16.0),
        (-260.0, 90.0, -420.0, 24.0),
        (520.0, 30.0, -300.0, 14.0),
        (640.0, 110.0, -520.0, 30.0),
        (80.0, 150.0, -600.0, 20.0),
        (-420.0, -60.0, 120.0, 22.0),
        (700.0, -40.0, 60.0, 18.0),
        (240.0, -120.0, 340.0, 26.0),
        (-120.0, -150.0, 300.0, 14.0),
    ];
    for (x, y, z, size) in rocks {
        let x = land.r(x);
        rock(&mut land.m, [x, y, z], size);
    }
    land.moving(Motion::Drifts, 0.42, probe);
    Sky {
        stars: 2.0,
        reach: (1_000_000.0, 2_000_000.0),
        ..Sky::new(0x04_050c, 0x0b_0e20, 0x06_070f)
    }
}
