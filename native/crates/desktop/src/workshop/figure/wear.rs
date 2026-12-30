//! The tie, the lanyard and the badge with the agent's small mark.

use super::super::math::V3;
use super::body::Agent;
use super::calc::between;
use super::clothes::behind;
use super::fit::Fit;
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

const M: f32 = 0.0105;

const CLAUDE: &[Piece] = &[
    (0.0, -0.012, M * 3.0, M * 2.0, 0xd9_7757, 0.0015),
    (-M, -0.028, M * 0.6, M, 0xd9_7757, 0.0015),
    (M, -0.028, M * 0.6, M, 0xd9_7757, 0.0015),
    (-M * 0.7, -0.010, M * 0.4, M * 0.7, 0x2b_1410, 0.0025),
    (M * 0.7, -0.010, M * 0.4, M * 0.7, 0x2b_1410, 0.0025),
];
const CODEX: &[Piece] = &[
    (0.0, -0.006, M * 2.0, M, 0xb1_a7ff, 0.0015),
    (0.0, -0.016, M * 3.4, M, 0x7a_9dff, 0.0015),
    (0.0, -0.026, M * 2.6, M, 0x39_41ff, 0.0015),
];
const ANTIGRAVITY: &[Piece] = &[
    (0.0, -0.004, M * 1.4, M, 0xfb_bc04, 0.0015),
    (0.0, -0.014, M * 2.4, M, 0xea_4335, 0.0015),
    (-M * 1.1, -0.027, M * 1.1, M * 1.6, 0x42_85f4, 0.0015),
    (M * 1.1, -0.027, M * 1.1, M * 1.6, 0x34_a853, 0.0015),
];

pub fn badge(shape: &mut Shape, fit: &Fit) {
    let s = fit.s;
    let y = badge_y(fit);
    let z = fit.front(0.0, y, 0.0)[2] + 0.014;
    let bind = Bind::One(fit.waist().at([0.0, y, 0.0]));
    let card: [Piece; 2] = [
        (0.0, 0.0, 0.062, 0.088, 0xf4_f4ee, 0.0),
        (
            0.0,
            0.034,
            0.062,
            0.020,
            marks(fit.spec.agent).color,
            0.0012,
        ),
    ];
    let mark = match fit.spec.agent {
        Agent::Claude => CLAUDE,
        Agent::Codex => CODEX,
        Agent::Antigravity => ANTIGRAVITY,
    };
    let part = shape.begin();
    for &(x, up, wide, high, color, out) in card.iter().chain(mark) {
        let center = [x * s, y + up * s, z + out];
        let half = [wide * s / 2.0, high * s / 2.0, 0.003 + out];
        shape.block(center, half, color, bind);
    }
    shape.end(part, None);
}
