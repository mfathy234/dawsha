//! The head: a face with painted shade, two-tone lips and ears; `eyes` and `hair` do the rest.

use super::super::blocks::mix;
use super::super::math::V3;
use super::body::joint;
use super::calc::{between, bump, signed_pow, smooth, table};
use super::fit::Fit;
use super::mesh::{on, Ring, Shape};
use super::paint::Paint;
use super::{eyes, hair, style};
use std::f32::consts::PI;

/// Height from chin to crown, half width, half depth and centre of the head.
const HEAD: [[f32; 4]; 16] = [
    [0.0, 0.020, 0.016, 0.056],
    [0.04, 0.036, 0.032, 0.046],
    [0.12, 0.051, 0.052, 0.029],
    [0.20, 0.060, 0.065, 0.018],
    [0.27, 0.0655, 0.075, 0.010],
    [0.33, 0.069, 0.0815, 0.006],
    [0.37, 0.0705, 0.0845, 0.004],
    [0.43, 0.072, 0.088, 0.001],
    [0.50, 0.0735, 0.091, -0.001],
    [0.56, 0.0745, 0.093, -0.003],
    [0.63, 0.075, 0.095, -0.005],
    [0.72, 0.075, 0.096, -0.007],
    [0.82, 0.070, 0.092, -0.010],
    [0.92, 0.053, 0.073, -0.012],
    [0.98, 0.027, 0.038, -0.012],
    [1.0, 0.0, 0.0, -0.012],
];
const NOSE: [[f32; 2]; 9] = [
    [0.285, 0.0],
    [0.305, 0.010],
    [0.335, 0.030],
    [0.365, 0.036],
    [0.40, 0.027],
    [0.455, 0.016],
    [0.50, 0.009],
    [0.545, 0.005],
    [0.60, 0.0],
];
/// How square the face is from above.
const SQUARE: f32 = 2.3;

/// The surface of one head.
pub struct Skull {
    pub size: f32,
    pub high: f32,
    pub chin: f32,
    jaw: f32,
}

impl Skull {
    pub fn new(fit: &Fit) -> Self {
        Self {
            size: fit.head,
            high: fit.head_high,
            chin: fit.chin,
            jaw: fit.spec.jaw,
        }
    }

    fn wide(&self, t: f32) -> f32 {
        table(&HEAD, t, 1) * self.size * between(self.jaw, 1.0, smooth(0.12, 0.36, t))
    }

    /// How far the features stand out, at `a` from the nose and height `t`.
    fn features(&self, a: f32, t: f32) -> f32 {
        let nose = bump(a, 0.0, between(0.16, 0.10, smooth(0.36, 0.50, t))) * table(&NOSE, t, 1);
        self.size
            * (nose
                + 0.006 * bump(a, 0.19, 0.05) * bump(t, 0.322, 0.018)
                + 0.0045 * bump(a, 0.0, 0.30) * bump(t, 0.235, 0.030)
                - 0.0015 * bump(a, 0.0, 0.22) * bump(t, 0.235, 0.006)
                - 0.003 * bump(a, 0.0, 0.25) * bump(t, 0.175, 0.022)
                + 0.0035 * bump(a, 0.0, 0.30) * bump(t, 0.085, 0.05)
                + 0.003 * smooth(0.9, 0.4, a) * bump(t, 0.575, 0.035)
                - 0.006 * bump(a, 0.37, 0.14) * bump(t, 0.50, 0.04)
                + 0.0025 * bump(a, 0.80, 0.25) * bump(t, 0.40, 0.07))
    }

    /// The point at `angle` from the nose and height `t`, `off` outside the skin, with the features when `face`.
    pub fn point(&self, angle: f32, t: f32, off: f32, face: bool) -> V3 {
        let held = t.clamp(0.0, 1.0);
        let wide = self.wide(held);
        let deep = table(&HEAD, held, 2) * self.size;
        let middle = table(&HEAD, held, 3) * self.size;
        let (sin, cos) = angle.sin_cos();
        let power = 2.0 / if cos > 0.0 { SQUARE } else { 2.0 };
        let x = signed_pow(sin, power) * (wide + off);
        let mut z = middle + signed_pow(cos, power) * (deep + off);
        if face && cos > 0.0 {
            z += self.features(sin.atan2(cos).abs(), held);
        }
        [x, self.chin + t * self.high, z]
    }

    /// A point on the face by how far it lies from the middle and how high, lifted off the skin.
    pub fn spot(&self, x: f32, t: f32, lift: f32) -> V3 {
        let held = t.clamp(0.0, 1.0);
        let part = (x.abs() / self.wide(held)).min(1.0).powf(SQUARE / 2.0);
        let angle = part.copysign(x).clamp(-1.0, 1.0).asin();
        let p = self.point(angle, t, 0.0, true);
        let middle = table(&HEAD, held, 3) * self.size;
        let out = p[0].hypot(p[2] - middle);
        let long = if out > 0.0 { out } else { 1.0 };
        [
            p[0] + p[0] / long * lift,
            p[1],
            p[2] + (p[2] - middle) / long * lift,
        ]
    }

    /// Inside the head: what its parts look away from.
    pub fn middle(&self) -> V3 {
        [0.0, self.chin + self.high * 0.55, 0.0]
    }
}

/// Shade under the nose, round the eyes, under the lip and the chin; a little warmth on the cheeks.
fn face_color(fit: &Fit, a: f32, t: f32) -> u32 {
    let skin = fit.spec.skin;
    if a > 1.7 {
        return skin;
    }
    let shade = 0.34 * bump(a, 0.0, 0.15) * bump(t, 0.295, 0.013)
        + 0.11 * bump(a, 0.15, 0.045) * bump(t, 0.42, 0.07)
        + 0.12 * bump(a, 0.37, 0.15) * bump(t, 0.512, 0.035)
        + 0.10 * bump(a, 0.0, 0.2) * bump(t, 0.185, 0.02)
        + 0.16 * smooth(0.09, 0.0, t);
    let warm = 0.20 * bump(a, 0.66, 0.2) * bump(t, 0.37, 0.06);
    mix(mix(skin, fit.warm, warm), fit.shade, shade.clamp(0.0, 0.5))
}

fn skin(shape: &mut Shape, fit: &Fit, skull: &Skull) {
    const HALF: [f32; 13] = [
        0.0, 5.0, 10.0, 15.5, 21.0, 28.0, 36.0, 46.0, 58.0, 72.0, 90.0, 115.0, 147.0,
    ];
    const HEIGHTS: [f32; 22] = [
        0.0, 0.04, 0.10, 0.155, 0.19, 0.215, 0.235, 0.255, 0.285, 0.305, 0.335, 0.365, 0.40, 0.455,
        0.50, 0.545, 0.60, 0.68, 0.78, 0.88, 0.95, 0.985,
    ];
    let mut angles = HALF.to_vec();
    angles.push(180.0);
    angles.extend(HALF[1..].iter().rev().map(|d| -d));
    let mut rings: Vec<Ring> = HEIGHTS
        .iter()
        .map(|&t| {
            let points = angles
                .iter()
                .map(|d| skull.point(d.to_radians(), t, 0.0, true))
                .collect();
            let colors = angles
                .iter()
                .map(|d| face_color(fit, d.to_radians().abs(), t))
                .collect();
            Ring {
                paint: Paint::Given(colors),
                ..Ring::new(points, fit.spec.skin, on(joint::HEAD))
            }
        })
        .collect();
    let top = rings.len() - 1;
    rings[top].tip = Some([0.0, skull.chin + skull.high, -0.012 * skull.size]);
    shape.tube(&rings);
}

pub fn ear(shape: &mut Shape, fit: &Fit, skull: &Skull, side: f32) {
    let size = skull.size;
    let mark = shape.begin();
    let p = skull.point(side * 97.0_f32.to_radians(), 0.45, 0.0, true);
    let center = [p[0] + side * 0.001 * size, p[1], p[2] - 0.004 * size];
    let r = [0.006 * size, 0.028 * size, 0.0155 * size];
    let first = shape.count();
    let color = mix(fit.spec.skin, fit.warm, 0.12);
    let shade = fit.shade;
    let (sin, cos) = (-side * 0.26).sin_cos();
    shape.oval(center, r, color, on(joint::HEAD), 8, 5);
    // Turned out a little at the back, and darker in the hollow.
    shape.reshape(first, |at, held| {
        let dx = at[0] - center[0];
        let dy = (at[1] - center[1]) / r[1];
        let dz = at[2] - center[2];
        let painted = if side * dx / r[0] > 0.5 {
            mix(color, shade, 0.5 * (1.0 - dy * dy))
        } else {
            held
        };
        let turned = [
            center[0] + dx * cos + dz * sin,
            at[1],
            center[2] - dx * sin + dz * cos,
        ];
        (turned, painted)
    });
    shape.end(mark, None);
}

/// The upper lip darker, the lower one lighter, and a thin line between them.
fn lips(shape: &mut Shape, fit: &Fit, skull: &Skull) {
    const ACROSS: [f32; 7] = [-1.0, -0.66, -0.33, 0.0, 0.33, 0.66, 1.0];
    let line = |u: f32| 0.0007 * u * u;
    let top = |u: f32| line(u) + 0.0046 * (1.0 - u * u).powf(0.7) * (1.0 - 0.2 * bump(u, 0.0, 0.2));
    let foot = |u: f32| line(u) - 0.0062 * (1.0 - u * u).powf(0.6);
    let at = |u: f32, v: f32, lift: f32| {
        skull.spot(u * 0.0235 * skull.size, 0.235 + v / 0.23, lift * skull.size)
    };
    let skin = fit.spec.skin;
    let upper = mix(skin, 0x8e_3b3a, 0.46);
    let lower = mix(skin, 0xc2_6863, 0.42);
    let seam = mix(skin, 0x3a_1a18, 0.62);
    let bind = on(joint::HEAD);
    let middle = skull.middle();

    let mark = shape.begin();
    let a = ACROSS.map(|u| at(u, line(u), 0.0018));
    let b = ACROSS.map(|u| at(u, top(u), 0.0013));
    shape.strip(&a, upper, &b, mix(upper, skin, 0.35), bind);
    shape.end(mark, Some(middle));

    let mark = shape.begin();
    let a = ACROSS.map(|u| at(u, foot(u), 0.0013));
    let b = ACROSS.map(|u| at(u, line(u), 0.0018));
    shape.strip(&a, mix(lower, skin, 0.5), &b, lower, bind);
    shape.end(mark, Some(middle));

    let mark = shape.begin();
    let a = ACROSS.map(|u| at(u, line(u) - 0.00055, 0.0024));
    let b = ACROSS.map(|u| at(u, line(u) + 0.00055, 0.0024));
    shape.strip(&a, seam, &b, seam, bind);
    shape.end(mark, Some(middle));
}

pub fn build(shape: &mut Shape, fit: &Fit) {
    let skull = Skull::new(fit);
    let style = style::hair(fit.spec.hair);
    skin(shape, fit, &skull);
    for side in [1.0, -1.0] {
        eyes::eye(shape, fit, &skull, side);
        eyes::brow(shape, fit, &skull, side);
        if style.ears {
            ear(shape, fit, &skull, side);
        }
    }
    lips(shape, fit, &skull);
    hair::cover(shape, fit, &skull, &style);
    if fit.spec.hair == super::body::Hair::Bun {
        let mark = shape.begin();
        let p = skull.point(PI, 0.74, 0.0, true);
        let size = skull.size;
        let center = [0.0, p[1] + 0.006, p[2] - 0.026 * size];
        let r = [0.040 * size, 0.038 * size, 0.040 * size];
        shape.oval(center, r, fit.spec.hair_color, on(joint::HEAD), 8, 4);
        shape.end(mark, None);
    }
    if style.cloth {
        hair::scarf(shape, fit, &skull);
    }
}
