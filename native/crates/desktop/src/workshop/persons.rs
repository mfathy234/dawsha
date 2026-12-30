//! Draws the people of the white office where they stand, and what belongs to them at a desk: the chair and the
//! picture on the terminal.

use super::blocks::{chance, Blocks, Place};
use super::figure::body::JOINTS;
use super::figure::mesh::{Mesh, POINT};
use super::figure::pose;
use super::figure::turn::Turn;
use super::gpu_figures::NUMBERS;
use super::math::V3;
use super::staff::{Member, UNIT};

const CLOTH: u32 = 0x08_5a54;
const DARK: u32 = 0x1b_2422;
/// How high the seat of a chair is that nobody sits on.
pub const SEAT: f32 = 5.9;

/// The points of everybody in one picture, as the graphics card reads them.
#[derive(Debug, Default)]
pub struct Flesh {
    pub points: Vec<f32>,
    pub order: Vec<u32>,
}

/// A point or a direction taken along by two joints, each for its share.
fn carried(joints: &[[f32; 12]; JOINTS], point: &[f32], from: usize, whole: f32) -> V3 {
    let p = [point[from], point[from + 1], point[from + 2]];
    let by = |joint: f32| {
        let m = &joints[(joint as usize).min(JOINTS - 1)];
        [0, 1, 2].map(|row| {
            m[row * 4] * p[0]
                + m[row * 4 + 1] * p[1]
                + m[row * 4 + 2] * p[2]
                + m[row * 4 + 3] * whole
        })
    };
    let (first, second, share) = (by(point[9]), by(point[10]), point[11]);
    [0, 1, 2].map(|i| first[i] * share + second[i] * (1.0 - share))
}

/// Adds a mesh in the pose `joints` give it, standing at `at`.
fn posed(out: &mut Flesh, mesh: &Mesh, joints: &[[f32; 12]; JOINTS], at: &Place) {
    let first = u32::try_from(out.points.len() / NUMBERS).unwrap_or(0);
    let origin = at.point(0.0, 0.0, 0.0);
    out.points.reserve(mesh.count() * NUMBERS);
    for point in mesh.points.as_chunks::<POINT>().0 {
        let place = carried(joints, point, 0, 1.0);
        let normal = carried(joints, point, 3, 0.0);
        let turned = at.point(normal[0], normal[1], normal[2]);
        out.points
            .extend(at.point(place[0] * UNIT, place[1] * UNIT, place[2] * UNIT));
        out.points.extend([0, 1, 2].map(|i| turned[i] - origin[i]));
        out.points.extend_from_slice(&point[6..9]);
    }
    out.order
        .extend(mesh.order.iter().map(|corner| first + corner));
}

/// One person as it holds itself now, with the cup in its hand when it drinks.
pub fn person(out: &mut Flesh, member: &Member, cup: &Mesh, at: &Place) {
    let stance = pose::stance(&member.body, &member.shown);
    posed(
        out,
        &member.body.mesh,
        &pose::joints(&member.body, &stance),
        at,
    );
    if member.shown.cup {
        let [x, y, z] = pose::cup_at(&member.body, &stance);
        let rows = Turn::xyz(-member.shown.tilt, 0.0, 0.0).rows();
        let mut held = [[0.0; 12]; JOINTS];
        for (row, (turn, to)) in rows.into_iter().zip([x, y, z]).enumerate() {
            held[0][row * 4..row * 4 + 3].copy_from_slice(&turn);
            held[0][row * 4 + 3] = to;
        }
        posed(out, cup, &held, at);
    }
}

/// The chair of a desk, its seat `seat` high. It stands where the worker sits.
pub fn chair(out: &mut Blocks, at: &Place, seat: f32) {
    out.solid(at, [-3.4, seat - 1.0, -3.7, 6.8, 1.0, 6.6], CLOTH);
    out.solid(at, [-3.2, seat + 0.8, -4.5, 6.4, 6.4, 0.9], CLOTH);
    out.solid(at, [-0.4, seat - 1.0, -4.3, 0.8, 2.0, 0.5], DARK);
    out.solid(at, [-0.5, 1.0, -0.9, 1.0, (seat - 2.0).max(0.5), 1.0], DARK);
    out.solid(at, [-3.6, 0.3, -0.7, 7.2, 0.8, 0.6], DARK);
    out.solid(at, [-0.3, 0.3, -4.0, 0.6, 0.8, 7.2], DARK);
}

/// The picture on the terminal of a desk while somebody works at it: lines that come in, as on the laptops of the
/// other looks.
pub fn terminal(out: &mut Blocks, at: &Place, time: f32) {
    out.lit(at, [-3.9, 12.5, 14.3, 7.8, 5.0, 0.12], 0x0c_1a16);
    let page = (time * 1.4).floor();
    for row in 0..5u8 {
        let long = 1.6 + chance(page - f32::from(row)) * 5.0;
        let color = [0x5f_e0b0, 0xa9_f0d0, 0xf2_c14e][usize::from(row) % 3];
        let up = 13.0 + f32::from(row) * 0.85;
        out.lit(at, [3.4 - long, up, 14.2, long, 0.36, 0.1], color);
    }
}
