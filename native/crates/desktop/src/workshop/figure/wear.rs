//! The tie, the lanyard and the badge with the agent's logo.

use super::super::math::V3;
use super::calc::between;
use super::clothes::behind;
use super::fit::Fit;
use super::logo::logo;
use super::mesh::{ring, Bind, Ring, Shape};
use super::paint::tone;
use super::style::marks;

pub fn tie(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let color = marks(fit.spec.agent).tie;
    let knot_y = fit.neck_y - 0.010 * s;
    let knot_z = fit.front(0.0, knot_y, 0.0)[2] + 0.013;
    let bind = Bind::One(fit.waist().at([0.0, knot_y, 0.0]));
    let rows = [
        [0.017, 0.0185, 0.0095],
        [0.002, 0.0170, 0.0108],
        [-0.019, 0.0115, 0.0088],
    ];
    let knot = rows.map(|r: [f32; 3]| {
        let at = [0.0, knot_y + r[0] * s, knot_z - r[0] * 0.25];
        Ring::new(ring(at, r[1] * s, r[2] * s, 8, 2.6), color, bind)
    });
    shape.tube(&knot);
    let foot = fit.opening_foot();
    let blade: Vec<Vec<V3>> = (0..=8)
        .map(|i| {
            let part = i as f32 / 8.0;
            let y = between(knot_y - 0.016 * s, foot + 0.012 * s, part);
            let room = (fit.opening(y) - 0.004).max(0.001);
            let half = (between(0.013, 0.029, part) * s).min(room);
            vec![
                fit.front(-half, y, 0.008),
                fit.front(0.0, y, 0.0115),
                fit.front(half, y, 0.008),
            ]
        })
        .collect();
    shape.sheet(&blade, &[color], fit.waist(), behind(fit));
}

/// The height of the badge.
fn badge_y(fit: &Fit) -> f32 {
    let at = if fit.spec.jacket.is_some() {
        1.135
    } else {
        1.16
    };
    at * fit.s
}

/// The lanyard comes from under the collar down to the badge.
pub fn lanyard(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let strap = marks(fit.spec.agent).strap;
    let (steps, shade) = if strap.len() > 1 { (16, 0.0) } else { (8, 0.2) };
    let colors: Vec<u32> = strap.iter().map(|&color| tone(color, shade)).collect();
    for side in [1.0, -1.0] {
        let rows: Vec<Vec<V3>> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let y = between(fit.neck_y - 0.010 * s, badge_y(fit) + 0.05 * s, t);
                let x = side * between(0.072 * s, 0.006, t);
                vec![
                    fit.front(x - 0.0032, y, 0.0125),
                    fit.front(x + 0.0032, y, 0.0125),
                ]
            })
            .collect();
        shape.sheet(&rows, &colors, fit.waist(), behind(fit));
    }
}

/// One flat piece of the badge: across, up, width, height, colour and how far it stands out.
type Piece = (f32, f32, f32, f32, u32, f32);

/// From the middle of the logo to its edge, and how far it lies under the middle of the badge.
const LOGO: (f32, f32) = (0.044, 0.030);

/// A card with the agent's colour along its top and its logo, large enough to tell from across the room.
pub fn badge(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let y = badge_y(fit);
    let z = fit.front(0.0, y, 0.0)[2] + 0.016;
    let bind = Bind::One(fit.waist().at([0.0, y, 0.0]));
    let card: [Piece; 3] = [
        (0.0, -0.018, 0.110, 0.142, 0xfb_fbf8, 0.0),
        (
            0.0,
            0.041,
            0.110,
            0.024,
            marks(fit.spec.agent).color,
            0.0012,
        ),
        (0.0, 0.066, 0.026, 0.012, 0x6d_7780, 0.0010),
    ];
    let part = shape.begin();
    for (x, up, wide, high, color, out) in card {
        let center = [x * s, y + up * s, z + out];
        let half = [wide * s / 2.0, high * s / 2.0, 0.003 + out];
        shape.block(center, half, color, bind);
    }
    shape.end(part, None);
    let (size, low) = (LOGO.0 * s, y - LOGO.1 * s);
    for plate in logo(fit.spec.agent) {
        let out = z + if plate.over { 0.0057 } else { 0.0045 };
        let part = shape.begin();
        let mut made = Vec::with_capacity(plate.corners.len());
        for ([x, up], color) in plate.corners {
            let at = [x * size, low + up * size, out];
            made.push(shape.point(at, color, bind.at(at)));
        }
        for pair in made[1..].windows(2) {
            shape.tri(made[0], pair[0], pair[1]);
        }
        shape.end(part, Some([0.0, low, z - 1.0]));
    }
}
