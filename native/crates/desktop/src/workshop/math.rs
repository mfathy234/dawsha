//! The little algebra a camera needs.

pub type V3 = [f32; 3];
/// Column by column, as the shader reads it.
pub type M4 = [f32; 16];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn unit(a: V3) -> V3 {
    let long = dot(a, a).sqrt().max(1e-6);
    [a[0] / long, a[1] / long, a[2] / long]
}

pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4, at % 4);
        (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum()
    })
}

/// Looking from `eye` along `ahead`.
pub fn looking(eye: V3, ahead: V3) -> M4 {
    let back = unit([-ahead[0], -ahead[1], -ahead[2]]);
    let right = unit(cross([0.0, 1.0, 0.0], back));
    let up = cross(back, right);
    [
        right[0],
        up[0],
        back[0],
        0.0,
        right[1],
        up[1],
        back[1],
        0.0,
        right[2],
        up[2],
        back[2],
        0.0,
        -dot(right, eye),
        -dot(up, eye),
        -dot(back, eye),
        1.0,
    ]
}

/// A lens `fov` degrees high, with depth from 0 to 1.
pub fn lens(fov: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fov.to_radians() / 2.0).tan();
    let mut m = [0.0; 16];
    m[0] = f / aspect;
    m[5] = f;
    m[10] = far / (near - far);
    m[11] = -1.0;
    m[14] = near * far / (near - far);
    m
}

/// A lens without perspective, `half` to each side.
pub fn flat(half: f32, near: f32, far: f32) -> M4 {
    let mut m = [0.0; 16];
    m[0] = 1.0 / half;
    m[5] = 1.0 / half;
    m[10] = 1.0 / (near - far);
    m[14] = near / (near - far);
    m[15] = 1.0;
    m
}

/// Where a point lands: across and down from 0 to 1, or None behind the camera.
pub fn project(m: &M4, p: V3) -> Option<(f32, f32)> {
    let row = |r: usize| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
    let w = row(3);
    (w > 0.5).then(|| ((row(0) / w + 1.0) / 2.0, (1.0 - row(1) / w) / 2.0))
}

/// `a` turned towards `b` the short way round, by `share` of what is left.
pub fn turn(a: f32, b: f32, share: f32) -> f32 {
    let left = b - a;
    a + left.sin().atan2(left.cos()) * share
}
