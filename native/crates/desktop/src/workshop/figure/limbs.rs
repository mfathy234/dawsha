//! Arms, hands, legs, shoes and the neck.

use super::super::blocks::mix;
use super::body::{arm, joint, leg, Arm, Leg};
use super::calc::signed_pow;
use super::fit::Fit;
use super::mesh::{on, pair, ring, Bind, Ring, Shape};
use super::paint::Paint;
use std::f32::consts::TAU;

pub fn arm_and_hand(shape: &mut Shape, fit: &Fit, side: f32) {
    let joints = arm(side);
    let mut rings = shoulder(fit, joints, side);
    rings.extend(sleeve(fit, joints, side));
    shape.tube(&rings);
    palm(shape, fit, joints, side);
    for finger in [
        [0.0300, 0.0076, 0.070, 0.7],
        [0.0102, 0.0079, 0.078, 1.0],
        [-0.0096, 0.0076, 0.072, 1.15],
        [-0.0288, 0.0068, 0.057, 1.4],
    ] {
        one_finger(shape, fit, joints, side, finger);
    }
    thumb(shape, fit, joints, side);
}

/// The sleeve begins inside the chest, lying level, and turns down round the joint.
fn shoulder(fit: &Fit, joints: Arm, side: f32) -> Vec<Ring> {
    let s = fit.s;
    let x = side * fit.reach;
    let (round, drop) = (0.030 * s, 0.058 * s);
    let bends: [(f32, f32, f32); 4] = [
        (18.0, 0.038, 0.2),
        (40.0, 0.047, 0.5),
        (64.0, 0.052, 0.8),
        (90.0, 0.0525, 0.95),
    ];
    bends
        .iter()
        .map(|&(degrees, r, share)| {
            let (lean_sin, lean_cos) = degrees.to_radians().sin_cos();
            let cx = x - side * round * (1.0 - lean_sin);
            let cy = fit.shoulder_y - drop + round * lean_cos;
            let wide = r * fit.limb;
            let points = (0..10)
                .map(|k| {
                    let (sin, cos) = (k as f32 / 10.0 * TAU).sin_cos();
                    [
                        cx + wide * sin * lean_sin,
                        cy + side * wide * sin * lean_cos,
                        wide * 1.05 * cos,
                    ]
                })
                .collect();
            Ring::new(
                points,
                fit.cover,
                pair(joints.shoulder, joint::SPINE, share),
            )
        })
        .collect()
}

/// The arm from under the shoulder to the wrist: height, radius and colour.
fn sleeve(fit: &Fit, joints: Arm, side: f32) -> Vec<Ring> {
    let s = fit.s;
    let x = side * fit.reach;
    let elbow = fit.rest[joints.elbow][1];
    let wrist = fit.rest[joints.wrist][1];
    let (cover, skin, shirt) = (fit.cover, fit.spec.skin, fit.spec.shirt);
    let mut rows = vec![
        (fit.shoulder_y - 0.115 * s, 0.0515, cover),
        (fit.shoulder_y - 0.18 * s, 0.050, cover),
        (elbow + 0.055 * s, 0.047, cover),
    ];
    if fit.spec.rolled {
        let roll = mix(shirt, 0x6b_7f86, 0.16);
        rows.extend([
            (elbow + 0.035 * s, 0.052, roll),
            (elbow - 0.015 * s, 0.052, roll),
            (elbow - 0.017 * s, 0.044, skin),
            (elbow - 0.055 * s, 0.043, skin),
            (elbow - 0.15 * s, 0.039, skin),
            (wrist + 0.015 * s, 0.0325, skin),
        ]);
    } else {
        rows.extend([
            (elbow, 0.046, cover),
            (elbow - 0.055 * s, 0.045, cover),
            (elbow - 0.15 * s, 0.043, cover),
            (wrist + 0.042 * s, 0.040, cover),
            (wrist + 0.040 * s, 0.037, shirt),
            (wrist + 0.016 * s, 0.036, shirt),
        ]);
    }
    let bind = Bind::Hinge {
        upper: joints.shoulder,
        lower: joints.elbow,
        at: elbow,
        half: 0.055 * s,
    };
    rows.into_iter()
        .map(|(y, r, color)| {
            let points = ring([x, y, 0.0], r * fit.limb, r * fit.limb * 1.05, 10, 2.0);
            Ring {
                paint: Paint::Sleeve { s, elbow, skin },
                ..Ring::new(points, color, bind)
            }
        })
        .collect()
}

fn palm(shape: &mut Shape, fit: &Fit, joints: Arm, side: f32) {
    let x = side * fit.reach;
    let wrist = fit.rest[joints.wrist][1];
    let rows = [
        [0.022, 0.0245, 0.030],
        [-0.02, 0.0205, 0.034],
        [-0.055, 0.0165, 0.041],
        [-0.084, 0.0145, 0.040],
    ];
    let rings = rows.map(|r: [f32; 3]| {
        let at = [x, wrist + r[0] * fit.s, 0.002];
        let points = ring(at, r[1] * fit.hand, r[2] * fit.hand, 8, 2.4);
        Ring::new(points, fit.spec.skin, on(joints.wrist))
    });
    shape.tube(&rings);
}

/// `finger` is where it sits across the palm, its radius, its length and how much it curls at rest: the little one
/// most. It bends at the knuckle and again half way down, and stands a little apart from its neighbours.
fn one_finger(shape: &mut Shape, fit: &Fit, joints: Arm, side: f32, finger: [f32; 4]) {
    let [across, r, long, curl] = finger;
    let (s, hand) = (fit.s, fit.hand);
    let x = side * fit.reach;
    let knuckle = fit.rest[joints.fingers][1];
    let part = |down: f32, off: f32, thin: f32, bind: Bind| {
        let at = [
            x - side * off * curl * hand,
            knuckle - down * long * s,
            across * (1.0 + 0.12 * down.max(0.0)) * hand,
        ];
        let points = ring(at, 0.0082 * hand * thin, r * hand * thin, 6, 2.0);
        Ring::new(points, fit.spec.skin, bind)
    };
    let mut rings = [
        part(-0.06, 0.0, 1.0, on(joints.wrist)),
        part(0.30, 0.003, 0.98, on(joints.fingers)),
        part(0.56, 0.008, 0.92, pair(joints.fingers, joints.tips, 0.5)),
        part(0.88, 0.016, 0.80, on(joints.tips)),
    ];
    rings[3].tip = Some([
        x - side * 0.021 * curl * hand,
        knuckle - long * s,
        across * 1.12 * hand,
    ]);
    shape.tube(&rings);
}

fn thumb(shape: &mut Shape, fit: &Fit, joints: Arm, side: f32) {
    let (s, hand) = (fit.s, fit.hand);
    let x = side * fit.reach;
    let wrist = fit.rest[joints.wrist][1];
    let rows = [
        (0.020, 0.004, 0.018, 0.0130, joints.wrist),
        (0.046, 0.010, 0.038, 0.0118, joints.thumb),
        (0.074, 0.019, 0.054, 0.0102, joints.thumb),
        (0.092, 0.025, 0.062, 0.0080, joints.thumb),
    ];
    let mut rings = rows.map(
        |(down, off, out, r, carried): (f32, f32, f32, f32, usize)| {
            let at = [x - side * off * hand, wrist - down * s, out * hand];
            let points = ring(at, r * hand, r * hand, 6, 2.0);
            Ring::new(points, fit.spec.skin, on(carried))
        },
    );
    rings[3].tip = Some([x - side * 0.028 * hand, wrist - 0.100 * s, 0.066 * hand]);
    shape.tube(&rings);
}

pub fn leg_and_shoe(shape: &mut Shape, fit: &Fit, side: f32) {
    let joints = leg(side);
    let x = side * 0.088 * fit.s * fit.spec.hips;
    trouser_leg(shape, fit, joints, x);
    let ankle = fit.rest[joints.ankle][1];
    let sock = [[0.07, 0.037], [-0.012, 0.039]].map(|r: [f32; 2]| {
        let at = [x, ankle + r[0] * fit.s, 0.0];
        let points = ring(at, r[1] * fit.s, r[1] * fit.s, 8, 2.0);
        Ring::new(points, 0x20_242a, on(joints.knee))
    });
    shape.tube(&sock);
    shoe(shape, fit, joints, x);
}

fn trouser_leg(shape: &mut Shape, fit: &Fit, joints: Leg, x: f32) {
    let s = fit.s;
    let [hip, knee, ankle] = [joints.hip, joints.knee, joints.ankle].map(|j| fit.rest[j][1]);
    let rows = [
        (hip + 0.055 * s, 0.052),
        (hip + 0.02 * s, 0.077),
        (hip - 0.06 * s, 0.081),
        (hip - 0.18 * s, 0.075),
        (knee + 0.12 * s, 0.066),
        (knee + 0.06 * s, 0.061),
        (knee, 0.058),
        (knee - 0.06 * s, 0.056),
        (knee - 0.20 * s, 0.053),
        (ankle + 0.10 * s, 0.0525),
        (ankle + 0.03 * s, 0.052),
    ];
    let bind = Bind::Hinge {
        upper: joints.hip,
        lower: joints.knee,
        at: knee,
        half: 0.06 * s,
    };
    let rings = rows.map(|(y, r): (f32, f32)| {
        let points = ring([x, y, 0.0], r * fit.limb, r * fit.limb * 1.07, 10, 2.0);
        Ring {
            paint: Paint::Trousers {
                s,
                hip,
                knee,
                ankle,
            },
            ..Ring::new(points, fit.spec.trousers, bind)
        }
    });
    shape.tube(&rings);
}

/// Rings from heel to toe: how far forward, half the width and the height.
fn shoe(shape: &mut Shape, fit: &Fit, joints: Leg, x: f32) {
    let s = fit.s;
    let rows = [
        [-0.072, 0.026, 0.046],
        [-0.046, 0.037, 0.078],
        [0.0, 0.042, 0.092],
        [0.06, 0.046, 0.072],
        [0.12, 0.048, 0.052],
        [0.175, 0.043, 0.040],
        [0.212, 0.030, 0.028],
    ];
    let rings = rows.map(|[z, half, high]: [f32; 3]| {
        let points = (0..8)
            .map(|k| {
                let (sin, cos) = (k as f32 / 8.0 * TAU).sin_cos();
                let flat = if cos < 0.0 { 0.35 } else { 1.0 };
                [
                    x + half * s * sin,
                    (high / 2.0 + high / 2.0 * signed_pow(cos, flat)) * s,
                    z * s,
                ]
            })
            .collect();
        Ring::new(points, fit.spec.shoes, on(joints.ankle))
    });
    shape.tube(&rings);
}

pub fn neck(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let thick = s * (0.86 + 0.14 * fit.spec.build);
    let rows = [
        (
            fit.neck_y - 0.035 * s,
            0.056,
            0.057,
            -0.012,
            pair(joint::NECK, joint::SPINE, 0.4),
        ),
        (
            fit.neck_y + 0.035 * s,
            0.052,
            0.055,
            -0.009,
            on(joint::NECK),
        ),
        (
            fit.chin + 0.055 * fit.head,
            0.0495,
            0.053,
            -0.004,
            pair(joint::HEAD, joint::NECK, 0.5),
        ),
    ];
    let rings = rows.map(|(y, rx, rz, z, bind): (f32, f32, f32, f32, Bind)| {
        let points = ring([0.0, y, z * s], rx * thick, rz * thick, 10, 2.0);
        Ring::new(points, fit.spec.skin, bind)
    });
    shape.tube(&rings);
}
