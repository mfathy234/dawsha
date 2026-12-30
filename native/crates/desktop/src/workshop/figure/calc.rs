//! The small sums the figure is made with.

use super::super::math::V3;

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, by: f32) -> V3 {
    [a[0] * by, a[1] * by, a[2] * by]
}

/// `part` of the way from `a` to `b`.
pub fn between(a: f32, b: f32, part: f32) -> f32 {
    a + (b - a) * part
}

/// 0 before `a`, 1 after `b`, and soft in between; `a` may be the larger.
pub fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A soft hill of height 1 at `at`.
pub fn bump(v: f32, at: f32, wide: f32) -> f32 {
    (-((v - at) * (v - at)) / (2.0 * wide * wide)).exp()
}

/// A power that keeps the sign.
pub fn signed_pow(v: f32, power: f32) -> f32 {
    v.abs().powf(power).copysign(v)
}

/// Reads `column` of a table at `x` in its first column, straight between the rows and flat past the ends.
pub fn table<const N: usize>(rows: &[[f32; N]], x: f32, column: usize) -> f32 {
    if x <= rows[0][0] {
        return rows[0][column];
    }
    for pair in rows.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if x <= b[0] {
            return a[column] + (b[column] - a[column]) * (x - a[0]) / (b[0] - a[0]);
        }
    }
    rows[rows.len() - 1][column]
}
