//! The trunk, the hips, the open front and the shirt's collar.

use super::super::blocks::mix;
use super::super::math::V3;
use super::body::joint;
use super::calc::between;
use super::fit::Fit;
use super::mesh::{pair, ring, Ring, Shape};
use super::paint::{tone, Paint};
use std::f32::consts::{PI, TAU};

/// Behind the chest: what the sheets on the front look away from.
pub fn behind(fit: &Fit) -> V3 {
    [0.0, 1.3 * fit.s, -1.0]
}

pub fn trunk(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    // Where the jacket stands open the top of the trunk is shirt, or skin where the collar is open.
    let under = if fit.spec.tie {
        fit.spec.shirt
    } else {
        mix(fit.spec.skin, fit.shade, 0.10)
    };
    let top = fit.rows.len() - 1;
    let rings: Vec<Ring> = fit
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let color = if fit.spec.jacket.is_none() && i == 0 {
                0x23_201f
            } else {
                fit.cover
            };
            let points = ring([0.0, r[0], r[3]], r[1], r[2], 16, 2.5);
            let paint = if i == top {
                Paint::Throat { s, under }
            } else {
                Paint::Chest { s }
            };
            Ring {
                paint,
                ..Ring::new(points, color, fit.waist())
            }
        })
        .collect();
    shape.tube(&rings);
}

pub fn hips(shape: &mut Shape, fit: &Fit) {
    let rows = [
        [0.76, 0.115, 0.090],
        [0.82, 0.160, 0.116],
        [0.93, 0.166, 0.121],
        [0.968, 0.140, 0.104],
    ];
    let rings = rows.map(|r: [f32; 3]| {
        let at = [0.0, r[0] * fit.s, 0.003];
        let points = ring(
            at,
            r[1] * fit.wide * fit.spec.hips,
            r[2] * fit.deep,
            14,
            2.5,
        );
        Ring::new(
            points,
            fit.spec.trousers,
            pair(joint::PELVIS, joint::PELVIS, 1.0),
        )
    });
    shape.tube(&rings);
}

/// The shirt that shows under an open jacket, and the two lapels.
pub fn front(shape: &mut Shape, fit: &Fit, jacket: u32) {
    let s = fit.s;
    let foot = fit.opening_foot();
    let top = fit.neck_y + 0.011 * s;
    let rows: Vec<Vec<V3>> = (0..=6)
        .map(|i| {
            let y = between(foot, top, i as f32 / 6.0);
            let half = fit.opening(y);
            [-1.0, -0.5, 0.0, 0.5, 1.0]
                .map(|u| fit.front(u * half, y, 0.004))
                .to_vec()
        })
        .collect();
    shape.sheet(&rows, &[fit.spec.shirt], fit.waist(), behind(fit));
    for side in [1.0, -1.0] {
        lapel(shape, fit, jacket, side);
    }
}

fn lapel(shape: &mut Shape, fit: &Fit, jacket: u32, side: f32) {
    let s = fit.s;
    let foot = fit.opening_foot();
    let top = fit.neck_y + 0.011 * s;
    let rows: Vec<Vec<V3>> = (0..=7)
        .map(|i| {
            let t = i as f32 / 7.0;
            let y = between(foot - 0.004, top - 0.012 * s, t);
            let half = fit.opening(y.max(foot));
            let notch = if t > 0.86 { 0.62 } else { 1.0 };
            let wide = 0.050 * s * ((t * 1.25).min(1.0) * PI * 0.5).sin() * notch;
            vec![
                fit.front(side * (half - 0.003), y, 0.011),
                fit.front(side * (half + wide * 0.5), y, 0.009),
                fit.front(side * (half + wide), y, 0.004),
            ]
        })
        .collect();
    let color = mix(jacket, 0xff_ffff, 0.13);
    shape.sheet(&rows, &[color], fit.waist(), behind(fit));
}

/// The sizes the collar is made with.
struct Collar {
    s: f32,
    neck_y: f32,
    z: f32,
    r: f32,
    /// How far open it stands in front, as an angle.
    gap: f32,
    color: u32,
}

impl Collar {
    fn top(&self, angle: f32) -> f32 {
        let front = (angle.cos() * 0.5 + 0.5).powf(1.5);
        self.neck_y + between(0.036, 0.013, front) * self.s
    }
}

/// A low band round the back of the neck, open in front, and two points that fall on the chest.
pub fn collar(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let collar = Collar {
        s,
        neck_y: fit.neck_y,
        z: -0.010 * s,
        r: 0.068 * s,
        gap: if fit.spec.tie { 0.10 } else { 0.40 },
        color: mix(fit.spec.shirt, 0xff_ffff, 0.5),
    };
    collar_band(shape, &collar);
    for side in [1.0, -1.0] {
        // A grey point a little larger underneath, so that the white one shows on a white shirt.
        collar_point(
            shape,
            fit,
            &collar,
            side,
            (0.007, 0.0165, tone(fit.spec.shirt, 0.22)),
        );
        collar_point(shape, fit, &collar, side, (0.0, 0.019, collar.color));
    }
    if !fit.spec.tie {
        open_neck(shape, fit);
    }
}

fn collar_band(shape: &mut Shape, collar: &Collar) {
    let mut rows = [Vec::new(), Vec::new()];
    for i in 0..=14 {
        let angle = between(collar.gap, TAU - collar.gap, i as f32 / 14.0);
        let (sin, cos) = angle.sin_cos();
        let inner = collar.r - 0.006 * collar.s;
        rows[0].push([
            collar.r * sin,
            collar.neck_y - 0.016 * collar.s,
            collar.z + collar.r * cos,
        ]);
        rows[1].push([inner * sin, collar.top(angle), collar.z + inner * cos]);
    }
    let bind = pair(joint::NECK, joint::SPINE, 0.4);
    shape.sheet(&rows, &[collar.color], bind, [0.0, collar.neck_y, collar.z]);
}

/// `layer` is how much larger, how far off the chest and what colour.
fn collar_point(shape: &mut Shape, fit: &Fit, collar: &Collar, side: f32, layer: (f32, f32, u32)) {
    let (grow, lift, color) = layer;
    let s = fit.s;
    let mark = shape.begin();
    let out = if fit.spec.tie { 0.054 } else { 0.066 };
    let tip = fit.front(
        side * (out + grow * 0.6) * s,
        fit.neck_y - (0.058 + grow) * s,
        lift,
    );
    let r = collar.r + 0.002 * s + lift * 0.2;
    let first = shape.point(tip, color, fit.waist().at(tip));
    let bind = pair(joint::NECK, joint::SPINE, 0.4);
    let from = (collar.gap - grow * 6.0).max(0.02);
    let mut edge = [0; 4];
    for (i, slot) in edge.iter_mut().enumerate() {
        let angle = between(from, 1.25 + grow * 6.0, i as f32 / 3.0);
        let (sin, cos) = angle.sin_cos();
        let at = [
            side * r * sin,
            collar.top(angle) + 0.001,
            collar.z + r * cos,
        ];
        *slot = shape.point(at, color, bind.at(at));
    }
    for i in 0..3 {
        shape.tri(first, edge[i], edge[i + 1]);
    }
    shape.end(mark, Some([0.0, fit.neck_y - 0.03 * s, collar.z - 0.02]));
}

/// Without a tie the collar is open, and a little skin shows.
fn open_neck(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let rows: Vec<Vec<V3>> = (0..=4)
        .map(|i| {
            let t = i as f32 / 4.0;
            let y = between(fit.neck_y - 0.060 * s, fit.neck_y + 0.011 * s, t);
            let half = between(0.001, 0.025, t.powf(0.8)) * s;
            [-half, 0.0, half].map(|x| fit.front(x, y, 0.0065)).to_vec()
        })
        .collect();
    let color = mix(fit.spec.skin, fit.shade, 0.10);
    shape.sheet(&rows, &[color], fit.waist(), behind(fit));
}
