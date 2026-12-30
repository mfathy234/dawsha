//! The shell of hair over the head, and the scarf.

use super::super::math::V3;
use super::body::joint;
use super::calc::{signed_pow, smooth, table};
use super::fit::Fit;
use super::head::Skull;
use super::mesh::{on, pair, Bind, Ring, Shape};
use super::style::HairStyle;
use std::f32::consts::TAU;

/// Lines of hair round the head, and steps from the hairline to the crown.
const ROUND: usize = 40;
const UP: usize = 6;

/// One line of the shell, from the hairline up to the crown, at `angle` from the nose.
fn lock(skull: &Skull, style: &HairStyle, angle: f32) -> Vec<V3> {
    let (side, cos) = angle.sin_cos();
    let a = side.atan2(cos).abs().to_degrees();
    let parting = if style.lean > 0.0 {
        -0.035 * side * smooth(70.0, 0.0, a)
    } else {
        0.0
    };
    let from = table(style.line, a, 1) + parting;
    (0..=UP)
        .map(|k| {
            let step = k as f32;
            let t = from + (1.0 - from) * (step / UP as f32).powf(0.9);
            let mut thick = (style.thick + style.thick * style.lean * side)
                * skull.size
                * (0.25 + 0.75 * (step / 1.6).min(1.0));
            thick *= 1.0 + style.lumps * (angle * 5.0 + step * 1.9).sin();
            let held = style.hang.map_or(t, |hang| t.max(hang));
            let mut p = skull.point(angle, held, thick + 0.0025, false);
            p[1] = skull.chin + t * skull.high + style.top * skull.size * smooth(0.55, 1.0, t);
            if let Some(hang) = style.hang.filter(|hang| t < *hang) {
                let drop = hang - t;
                p[0] *= 1.0 - drop * 0.34;
                p[2] *= 1.0 - drop * 0.30;
            }
            p
        })
        .collect()
}

pub fn cover(shape: &mut Shape, fit: &Fit, skull: &Skull, style: &HairStyle) {
    let mark = shape.begin();
    let locks: Vec<Vec<V3>> = (0..ROUND)
        .map(|i| lock(skull, style, i as f32 / ROUND as f32 * TAU))
        .collect();
    let color = fit.spec.hair_color;
    let bind = |p: V3| {
        if style.cloth && p[1] < skull.chin - 0.01 {
            pair(joint::HEAD, joint::NECK, 0.5)
        } else {
            on(joint::HEAD)
        }
    };
    for i in 0..ROUND {
        let mut a = [0; UP + 1];
        let mut b = [0; UP + 1];
        for (slot, &p) in a.iter_mut().zip(&locks[i]) {
            *slot = shape.point(p, color, bind(p).at(p));
        }
        for (slot, &p) in b.iter_mut().zip(&locks[(i + 1) % ROUND]) {
            *slot = shape.point(p, color, bind(p).at(p));
        }
        for (near, far) in a.windows(2).zip(b.windows(2)) {
            shape.tri(near[0], far[0], far[1]);
            shape.tri(near[0], far[1], near[1]);
        }
    }
    shape.end(mark, Some(skull.middle()));
}

/// One fold of the scarf, from under the chin outwards.
struct Fold {
    wide: f32,
    side_y: f32,
    /// How far forward; on the chest when None.
    front_z: Option<f32>,
    front_y: f32,
    back_z: f32,
    back_y: f32,
    bind: Bind,
}

fn fold(wide: f32, side_y: f32, front: (Option<f32>, f32), back: (f32, f32), bind: Bind) -> Fold {
    Fold {
        wide,
        side_y,
        front_z: front.0,
        front_y: front.1,
        back_z: back.0,
        back_y: back.1,
        bind,
    }
}

fn folds(fit: &Fit, skull: &Skull) -> [Fold; 6] {
    let s = fit.s;
    let (size, high, chin) = (skull.size, skull.high, skull.chin);
    let neck = fit.neck_y;
    let chin_z = skull.point(0.0, 0.03, 0.0, true)[2];
    let [over, out, edge] = shoulder_folds(fit);
    [
        fold(
            0.052 * size,
            chin + 0.42 * high,
            (Some(chin_z - 0.014 * size), chin - 0.001),
            (0.070 * size, chin + 0.36 * high),
            pair(joint::HEAD, joint::NECK, 0.7),
        ),
        fold(
            0.085 * size,
            chin + 0.38 * high,
            (Some(chin_z + 0.007 * size), chin - 0.013 * size),
            (0.100 * size, chin + 0.30 * high),
            pair(joint::HEAD, joint::NECK, 0.6),
        ),
        fold(
            0.088 * s,
            fit.slope(0.088 * s) + 0.014 * s,
            (Some(0.092 * s), neck + 0.012 * s),
            (0.106 * s, neck + 0.022 * s),
            pair(joint::NECK, joint::SPINE, 0.5),
        ),
        over,
        out,
        edge,
    ]
}

/// The three folds that lie over the shoulders.
fn shoulder_folds(fit: &Fit) -> [Fold; 3] {
    let (s, top, reach) = (fit.s, fit.shoulder_y, fit.reach);
    let spine = on(joint::SPINE);
    [
        fold(
            0.136 * s,
            fit.slope(0.136 * s) + 0.011 * s,
            (None, top + 0.026 * s),
            (0.112 * s, top + 0.035 * s),
            spine,
        ),
        fold(
            reach + 0.002 * s,
            fit.slope(reach) + 0.008 * s,
            (None, top - 0.020 * s),
            (0.124 * s, top - 0.012 * s),
            spine,
        ),
        fold(
            reach + 0.013 * s,
            top + 0.020 * s,
            (None, top - 0.072 * s),
            (0.130 * s, top - 0.058 * s),
            spine,
        ),
    ]
}

/// The scarf goes on under the chin, round the neck and out over the shoulders as one cloth.
pub fn scarf(shape: &mut Shape, fit: &Fit, skull: &Skull) {
    let power = 2.0 / 2.2;
    let rings = folds(fit, skull).map(|f| {
        let front_z = f
            .front_z
            .unwrap_or_else(|| fit.front(0.0, f.front_y, 0.021)[2]);
        let points = (0..20)
            .map(|k| {
                let (sin, cos) = (k as f32 / 20.0 * TAU).sin_cos();
                let end_y = if cos > 0.0 { f.front_y } else { f.back_y };
                let z = if cos > 0.0 {
                    front_z * cos.powf(power)
                } else {
                    -f.back_z * (-cos).powf(power)
                };
                [
                    f.wide * signed_pow(sin, power),
                    f.side_y * sin * sin + end_y * cos * cos,
                    z,
                ]
            })
            .collect();
        Ring::new(points, fit.spec.hair_color, f.bind)
    });
    let mark = shape.begin();
    shape.loft(&rings, false);
    shape.end(mark, Some([0.0, fit.neck_y, 0.0]));
}
