//! The shell of hair over the head.

use super::super::math::V3;
use super::body::joint;
use super::calc::{add, scale, smooth, table};
use super::fit::Fit;
use super::head::Skull;
use super::mesh::{on, Shape};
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

/// Every line ends in one point at the crown, a little above the rest, so no skin shows through there.
fn crowned(locks: Vec<Vec<V3>>) -> Vec<Vec<V3>> {
    let share = 1.0 / locks.len().max(1) as f32;
    let ends = locks.iter().filter_map(|line| line.last());
    let top = ends.fold([0.0; 3], |held, p| add(held, scale(*p, share)));
    let mut out = locks;
    for end in out.iter_mut().filter_map(|line| line.last_mut()) {
        *end = [top[0], top[1] + 0.002, top[2]];
    }
    out
}

pub fn cover(shape: &mut Shape, fit: &Fit, skull: &Skull, style: &HairStyle) {
    let mark = shape.begin();
    let locks: Vec<Vec<V3>> = (0..ROUND)
        .map(|i| lock(skull, style, i as f32 / ROUND as f32 * TAU))
        .collect();
    let locks = crowned(locks);
    let color = fit.spec.hair_color;
    let bind = on(joint::HEAD);
    for i in 0..ROUND {
        let mut a = [0; UP + 1];
        let mut b = [0; UP + 1];
        for (slot, &p) in a.iter_mut().zip(&locks[i]) {
            *slot = shape.point(p, color, bind.at(p));
        }
        for (slot, &p) in b.iter_mut().zip(&locks[(i + 1) % ROUND]) {
            *slot = shape.point(p, color, bind.at(p));
        }
        for (near, far) in a.windows(2).zip(b.windows(2)) {
            shape.tri(near[0], far[0], far[1]);
            shape.tri(near[0], far[1], near[1]);
        }
    }
    shape.end(mark, Some(skull.middle()));
}
