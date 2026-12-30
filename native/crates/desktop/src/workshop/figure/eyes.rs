//! Eyes under lids, and brows. Sizes are in metres on a head of usual size.

use super::super::blocks::mix;
use super::super::math::V3;
use super::body::joint;
use super::calc::between;
use super::fit::Fit;
use super::head::Skull;
use super::mesh::{on, Shape};
use super::style;
use std::f32::consts::{PI, TAU};

const HALF_WIDE: f32 = 0.0158;
const HALF_HIGH: f32 = 0.0072;
const WHITE: u32 = 0xe4_e0d8;
const IRIS: u32 = 0x43_291b;
const PUPIL: u32 = 0x12_0e0c;
/// Round the almond: how far across, and on the upper lid (1), the lower (-1) or a corner (0).
const RIM: [(f32, f32); 10] = [
    (-1.0, 0.0),
    (-0.6, 1.0),
    (-0.2, 1.0),
    (0.2, 1.0),
    (0.6, 1.0),
    (1.0, 0.0),
    (0.6, -1.0),
    (0.2, -1.0),
    (-0.2, -1.0),
    (-0.6, -1.0),
];
const ALONG: [f32; 6] = [-1.02, -0.6, -0.2, 0.2, 0.6, 1.02];

fn upper(u: f32) -> f32 {
    HALF_HIGH * (1.0 - u * u).max(0.0).powf(0.75) + 0.0007 * u
}

fn lower(u: f32) -> f32 {
    -HALF_HIGH * 0.70 * (1.0 - u * u).max(0.0).powf(0.8) + 0.0007 * u
}

/// The open edge of the upper lid.
fn edge(u: f32) -> f32 {
    if u.abs() > 1.0 {
        0.0007 * u
    } else {
        upper(u) * 0.80
    }
}

fn crease(u: f32) -> f32 {
    HALF_HIGH * 1.05 * (1.0 - u * u / 1.25).max(0.0).powf(0.6)
        + 0.0032 * (1.0 - 0.35 * u * u)
        + 0.0007 * u
}

struct Eye<'a> {
    skull: &'a Skull,
    side: f32,
}

impl Eye<'_> {
    /// A place on the eye: across (-1 to 1, outwards), up in metres and how far off the skin.
    fn at(&self, u: f32, v: f32, lift: f32) -> V3 {
        let x = self.side * 0.0318 + self.side * u * HALF_WIDE;
        self.skull.spot(
            x * self.skull.size,
            0.503 + v / 0.23,
            lift * self.skull.size,
        )
    }

    fn rim(&self, grow: f32, lift: f32) -> [V3; 10] {
        RIM.map(|(u, lid)| {
            let v = if lid > 0.0 {
                upper(u) * grow
            } else if lid < 0.0 {
                lower(u) * grow
            } else {
                0.0007 * u
            };
            self.at(u * grow, v, lift)
        })
    }

    /// A line along the eye; `up` gives the height at each place.
    fn line(&self, squeeze: f32, lift: f32, up: impl Fn(f32) -> f32) -> [V3; 6] {
        ALONG.map(|u| self.at(u * squeeze, up(u * squeeze), lift))
    }
}

/// A pale almond and a dark iris cut by the lids.
fn ball(shape: &mut Shape, fit: &Fit, eye: &Eye) {
    let bind = on(joint::HEAD);
    let middle = eye.skull.middle();
    let colors = RIM.map(|(u, _)| mix(WHITE, fit.shade, 0.06 + 0.30 * u * u));
    let mark = shape.begin();
    let center = eye.at(0.0, 0.0008, 0.0030);
    shape.fan(center, WHITE, &eye.rim(1.0, 0.0026), &colors, bind);
    shape.end(mark, Some(middle));

    let mark = shape.begin();
    let iris: [V3; 10] = std::array::from_fn(|k| {
        let (sin, cos) = (k as f32 / 10.0 * TAU).sin_cos();
        let u = 0.0061 * cos / HALF_WIDE;
        let v = (0.0008 + 0.0061 * sin).max(lower(u) + 0.0002);
        eye.at(u, v.min(upper(u)), 0.0034)
    });
    let center = eye.at(0.0, 0.0005, 0.0037);
    shape.fan(center, PUPIL, &iris, &[IRIS], bind);
    shape.end(mark, Some(middle));
}

/// The upper lid with its lash line, and the rim of the lower one.
fn open_lids(shape: &mut Shape, fit: &Fit, eye: &Eye) {
    let skin = fit.spec.skin;
    let lid = mix(skin, fit.shade, 0.12);
    let lash = mix(skin, 0x1a_1210, 0.62);
    let bind = on(joint::HEAD);
    let middle = eye.skull.middle();

    let mark = shape.begin();
    let a = eye.line(1.0, 0.0042, edge);
    let b = eye.line(1.0, 0.0030, crease);
    shape.strip(&a, lid, &b, skin, bind);
    shape.end(mark, Some(middle));

    let mark = shape.begin();
    let a = eye.line(1.0, 0.0049, |u| {
        edge(u) - 0.0008 * (0.6 + 0.2 * (u + 1.0)) * (1.0 - 0.6 * u * u * u * u)
    });
    let b = eye.line(1.0, 0.0049, |u| edge(u) + 0.0002);
    shape.strip(&a, lash, &b, lash, bind);
    shape.end(mark, Some(middle));

    let mark = shape.begin();
    let a = eye.line(0.9, 0.0030, |u| lower(u) - 0.0010);
    let b = eye.line(0.9, 0.0034, |u| lower(u) - 0.0001);
    shape.strip(&a, skin, &b, mix(skin, fit.shade, 0.26), bind);
    shape.end(mark, Some(middle));
}

/// The closed lid lies over the eye; the lids' joint pulls it back into the head while the eye is open.
fn shut_lids(shape: &mut Shape, fit: &Fit, eye: &Eye) {
    let lid = mix(fit.spec.skin, fit.shade, 0.12);
    let lash = mix(fit.spec.skin, 0x1a_1210, 0.62);
    let bind = on(joint::LIDS);
    let middle = eye.skull.middle();

    let mark = shape.begin();
    let center = eye.at(0.0, 0.0008, 0.0062);
    shape.fan(center, lid, &eye.rim(1.1, 0.0056), &[lid], bind);
    shape.end(mark, Some(middle));

    let mark = shape.begin();
    let a = eye.line(0.92, 0.0066, |u| lower(u) - 0.0009);
    let b = eye.line(0.92, 0.0066, |u| lower(u) + 0.0003);
    shape.strip(&a, lash, &b, lash, bind);
    shape.end(mark, Some(middle));
}

pub fn eye(shape: &mut Shape, fit: &Fit, skull: &Skull, side: f32) {
    let eye = Eye { skull, side };
    ball(shape, fit, &eye);
    open_lids(shape, fit, &eye);
    shut_lids(shape, fit, &eye);
}

pub fn brow(shape: &mut Shape, fit: &Fit, skull: &Skull, side: f32) {
    let skin = fit.spec.skin;
    let color = if style::hair(fit.spec.hair).cloth {
        mix(skin, 0x2a_1d16, 0.5)
    } else {
        mix(mix(fit.spec.hair_color, 0x1a_1512, 0.3), skin, 0.34)
    };
    let edge_at = |i: usize, over: f32| {
        let u = i as f32 / 4.0;
        let x = side * between(0.011, 0.049, u) * skull.size;
        let t = 0.596 + 0.010 * (PI * u.powf(0.75)).sin() - 0.013 * u * u;
        let half = between(0.0026, 0.0012, u * u) / 0.23;
        skull.spot(x, t + over * half, 0.0022 * skull.size)
    };
    let a: [V3; 5] = std::array::from_fn(|i| edge_at(i, -1.0));
    let b: [V3; 5] = std::array::from_fn(|i| edge_at(i, 1.0));
    let mark = shape.begin();
    shape.strip(&a, color, &b, color, on(joint::HEAD));
    shape.end(mark, Some(skull.middle()));
}
