//! A rotation as a unit quaternion.

use super::super::math::{cross, V3};

/// x, y, z, w.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn(pub [f32; 4]);

/// The sine and cosine of half of each angle.
fn halves(x: f32, y: f32, z: f32) -> [(f32, f32); 3] {
    [x, y, z].map(|angle| (angle * 0.5).sin_cos())
}

impl Turn {
    pub const NONE: Self = Self([0.0, 0.0, 0.0, 1.0]);

    /// About y first, then x, then z, each about the turned axes.
    pub fn yxz(x: f32, y: f32, z: f32) -> Self {
        let [(s1, c1), (s2, c2), (s3, c3)] = halves(x, y, z);
        Self([
            s1 * c2 * c3 + c1 * s2 * s3,
            c1 * s2 * c3 - s1 * c2 * s3,
            c1 * c2 * s3 - s1 * s2 * c3,
            c1 * c2 * c3 + s1 * s2 * s3,
        ])
    }

    /// About x first, then y, then z, each about the turned axes.
    pub fn xyz(x: f32, y: f32, z: f32) -> Self {
        let [(s1, c1), (s2, c2), (s3, c3)] = halves(x, y, z);
        Self([
            s1 * c2 * c3 + c1 * s2 * s3,
            c1 * s2 * c3 - s1 * c2 * s3,
            c1 * c2 * s3 + s1 * s2 * c3,
            c1 * c2 * c3 - s1 * s2 * s3,
        ])
    }

    /// This turn after `next`: `next` is made inside this one's frame.
    pub fn then(self, next: Self) -> Self {
        let [ax, ay, az, aw] = self.0;
        let [bx, by, bz, bw] = next.0;
        Self([
            ax * bw + aw * bx + ay * bz - az * by,
            ay * bw + aw * by + az * bx - ax * bz,
            az * bw + aw * bz + ax * by - ay * bx,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
    }

    pub fn back(self) -> Self {
        let [x, y, z, w] = self.0;
        Self([-x, -y, -z, w])
    }

    pub fn apply(self, v: V3) -> V3 {
        let [x, y, z, w] = self.0;
        let t = cross([x, y, z], v).map(|part| part * 2.0);
        let u = cross([x, y, z], t);
        [
            v[0] + w * t[0] + u[0],
            v[1] + w * t[1] + u[1],
            v[2] + w * t[2] + u[2],
        ]
    }

    /// `part` of the way to `to`, the short way round.
    pub fn towards(self, to: Self, part: f32) -> Self {
        let a = self.0;
        let mut b = to.0;
        let mut cos: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        if cos < 0.0 {
            b = b.map(|v| -v);
            cos = -cos;
        }
        if cos >= 1.0 {
            return self;
        }
        let sin_squared = 1.0 - cos * cos;
        if sin_squared <= f32::EPSILON {
            let mixed: [f32; 4] = std::array::from_fn(|i| a[i] * (1.0 - part) + b[i] * part);
            let long = mixed.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            return Self(mixed.map(|v| v / long));
        }
        let sin = sin_squared.sqrt();
        let half = sin.atan2(cos);
        let from = ((1.0 - part) * half).sin() / sin;
        let onto = (part * half).sin() / sin;
        Self(std::array::from_fn(|i| a[i] * from + b[i] * onto))
    }

    /// The turn that carries the three axes onto `x`, `y` and `z`.
    pub fn of_axes(x: V3, y: V3, z: V3) -> Self {
        let (m11, m12, m13) = (x[0], y[0], z[0]);
        let (m21, m22, m23) = (x[1], y[1], z[1]);
        let (m31, m32, m33) = (x[2], y[2], z[2]);
        let trace = m11 + m22 + m33;
        if trace > 0.0 {
            let s = 0.5 / (trace + 1.0).sqrt();
            Self([(m32 - m23) * s, (m13 - m31) * s, (m21 - m12) * s, 0.25 / s])
        } else if m11 > m22 && m11 > m33 {
            let s = 2.0 * (1.0 + m11 - m22 - m33).sqrt();
            Self([0.25 * s, (m12 + m21) / s, (m13 + m31) / s, (m32 - m23) / s])
        } else if m22 > m33 {
            let s = 2.0 * (1.0 + m22 - m11 - m33).sqrt();
            Self([(m12 + m21) / s, 0.25 * s, (m23 + m32) / s, (m13 - m31) / s])
        } else {
            let s = 2.0 * (1.0 + m33 - m11 - m22).sqrt();
            Self([(m13 + m31) / s, (m23 + m32) / s, 0.25 * s, (m21 - m12) / s])
        }
    }

    /// The rotation matrix, row by row.
    pub fn rows(self) -> [[f32; 3]; 3] {
        let [x, y, z, w] = self.0;
        let (x2, y2, z2) = (x + x, y + y, z + z);
        let (xx, xy, xz) = (x * x2, x * y2, x * z2);
        let (yy, yz, zz) = (y * y2, y * z2, z * z2);
        let (wx, wy, wz) = (w * x2, w * y2, w * z2);
        [
            [1.0 - (yy + zz), xy - wz, xz + wy],
            [xy + wz, 1.0 - (xx + zz), yz - wx],
            [xz - wy, yz + wx, 1.0 - (xx + yy)],
        ]
    }
}
