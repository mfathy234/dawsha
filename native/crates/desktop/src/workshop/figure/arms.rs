//! Brings a wrist to a place, and turns a palm.

use super::super::math::{cross, dot, unit, V3};
use super::body::{arm, joint, Body};
use super::calc::{add, scale, sub};
use super::pose::Turns;
use super::turn::Turn;

/// How the forearm came to lie.
#[derive(Debug, Clone, Copy)]
pub struct Reach {
    /// The way from the elbow to the wrist.
    pub fore: V3,
    pub lies: Turn,
}

/// Bends shoulder and elbow on `side` so that the wrist comes to `target`; `pole` is where the elbow points.
pub fn reach(body: &Body, turns: &mut Turns, side: f32, target: V3, pole: V3) -> Reach {
    let joints = arm(side);
    let hips = turns.turn[joint::PELVIS];
    let chest = hips.then(turns.turn[joint::SPINE]);
    let spine = add(
        hips.apply(sub(body.rest[joint::SPINE], body.rest[joint::PELVIS])),
        turns.root,
    );
    let shoulder = add(
        chest.apply(sub(body.rest[joints.shoulder], body.rest[joint::SPINE])),
        spine,
    );
    let (a, b) = (body.upper, body.fore);
    let towards = sub(target, shoulder);
    let long = dot(towards, towards)
        .sqrt()
        .clamp((a - b).abs() + 0.01, a + b - 0.004);
    let way = unit(towards);
    let side_way = unit(sub(pole, scale(way, dot(pole, way))));
    let angle = ((a * a + long * long - b * b) / (2.0 * a * long))
        .clamp(-1.0, 1.0)
        .acos();
    let upper = add(scale(way, angle.cos()), scale(side_way, angle.sin()));
    let elbow = add(shoulder, scale(upper, a));
    let wrist = add(shoulder, scale(way, long));
    let fore = unit(sub(wrist, elbow));
    let x = unit(cross(way, side_way));
    let y = scale(upper, -1.0);
    let held = Turn::of_axes(x, y, cross(x, y));
    turns.turn[joints.shoulder] = chest.back().then(held);
    let bend = dot(upper, fore).clamp(-1.0, 1.0).acos();
    turns.turn[joints.elbow] = Turn::yxz(-bend, 0.0, 0.0);
    Reach {
        fore,
        lies: held.then(turns.turn[joints.elbow]),
    }
}

/// Twists the wrist so that the palm looks towards `to`, then bends it by `bend`.
pub fn palm(turns: &mut Turns, held: Reach, side: f32, to: V3, bend: f32) {
    let across = held.lies.apply([1.0, 0.0, 0.0]);
    let along = held.lies.apply([0.0, 0.0, 1.0]);
    let twist = (side * dot(along, to)).atan2(-side * dot(across, to));
    turns.turn[arm(side).wrist] = Turn::xyz(bend, twist, 0.0);
}
