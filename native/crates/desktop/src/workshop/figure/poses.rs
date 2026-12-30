//! The single poses.

use super::super::math::{cross, unit, V3};
use super::arms::{palm, reach};
use super::body::{arm, joint, leg, Body};
use super::calc::{add, between, smooth};
use super::pose::{stance, Around, Turns};
use super::turn::Turn;
use std::f32::consts::PI;

/// One moment of one figure.
pub struct Moment<'a> {
    pub body: &'a Body,
    pub around: &'a Around,
    pub t: f32,
}

impl Moment<'_> {
    fn breath(&self) -> f32 {
        (self.t * 1.5 + self.around.beat).sin() * 0.012
    }

    /// Above 0 while it says something with its hands.
    fn speaks(&self) -> f32 {
        if let Some(says) = self.around.says {
            return says.clamp(0.0, 1.0);
        }
        smooth(0.25, 0.5, (self.t * 0.9 + self.around.beat * 3.0).sin())
    }
}

fn set(out: &mut Turns, joint: usize, x: f32, y: f32, z: f32) {
    out.turn[joint] = Turn::yxz(x, y, z);
}

/// Turns a joint further, on top of what it has.
fn more(out: &mut Turns, joint: usize, x: f32, y: f32) {
    out.turn[joint] = out.turn[joint].then(Turn::yxz(x, y, 0.0));
}

/// How far a wrist is bent to follow a forearm that rises or falls.
fn tip(fore: V3) -> f32 {
    fore[1].clamp(-1.0, 1.0).asin()
}

/// 0 most of the time, and up to 1 for `long` seconds out of every `every`.
fn pulse(t: f32, every: f32, long: f32) -> f32 {
    let u = (t % every) / long;
    if u > 1.0 {
        return 0.0;
    }
    let high = (u * PI).sin().powi(2);
    if high > 0.5 {
        1.0
    } else {
        smooth(0.0, 0.5, high)
    }
}

/// A hanging arm: a little back at the shoulder, bent at the elbow, the palm to the leg, the fingers half curled.
fn relax(out: &mut Turns, side: f32, back: f32) {
    let joints = arm(side);
    set(out, joints.shoulder, back, 0.0, side * 0.085);
    set(out, joints.elbow, -0.44, 0.0, 0.0);
    set(out, joints.wrist, 0.0, -side * 0.3, 0.0);
    set(out, joints.fingers, 0.0, 0.0, -side * 0.42);
    set(out, joints.thumb, 0.0, 0.0, -side * 0.12);
}

fn sit(out: &mut Turns, body: &Body, hip: f32, knee: f32, open: f32) {
    out.root[1] = body.seat;
    for side in [1.0_f32, -1.0] {
        let joints = leg(side);
        set(out, joints.hip, -hip, 0.0, side * open);
        set(out, joints.knee, knee, 0.0, 0.0);
        set(out, joints.ankle, hip - knee, 0.0, 0.0);
    }
}

pub fn stand(out: &mut Turns, now: &Moment, lean: f32) {
    let (t, beat) = (now.t, now.around.beat);
    let sway = (t * 0.55 + beat).sin();
    let glance = 0.10 * (t * 0.31 + beat * 2.0).sin();
    set(out, joint::PELVIS, 0.0, 0.0, 0.02 * sway);
    set(
        out,
        joint::SPINE,
        lean + now.breath(),
        0.03 * (t * 0.4 + beat).sin(),
        -0.03 * sway,
    );
    set(out, joint::NECK, 0.02, glance, 0.01 * sway);
    set(out, joint::HEAD, 0.0, glance, 0.0);
    for side in [1.0_f32, -1.0] {
        set(out, leg(side).hip, 0.0, 0.0, side * 0.035 - 0.02 * sway);
        relax(out, side, 0.09 + 0.025 * (t * 0.5 + beat + side).sin());
    }
}

/// Both hands on the keys of a board at this height and distance, `wide` to each side.
fn hands_on_keys(out: &mut Turns, now: &Moment, high: f32, far: f32, wide: f32) {
    let (t, beat, s) = (now.t, now.around.beat, now.body.scale);
    for side in [1.0_f32, -1.0] {
        let hit = (t * 11.0 + side * 1.7 + beat * 5.0).sin().max(0.0);
        let target = [
            side * (wide + 0.028 * (t * 1.9 + side + beat).sin()),
            high + 0.062 + 0.012 * hit,
            far - 0.105 * s + 0.014 * (t * 1.3 + beat + side).sin(),
        ];
        let held = reach(now.body, out, side, target, [side * 0.55, -1.0, -0.45]);
        palm(out, held, side, [0.0, -1.0, 0.0], tip(held.fore) + 0.16);
        let curl = 0.32 + 0.22 * (t * 11.0 + side * 2.9 + beat * 5.0).sin();
        set(out, arm(side).fingers, 0.0, 0.0, -side * curl);
    }
}

/// Turns neck, head and a little of the back towards what it looks at.
fn look(out: &mut Turns, now: &Moment, part: f32) {
    let Some(to) = now.around.look else {
        return;
    };
    let yaw = to[0].atan2(to[2]).clamp(-1.25, 1.25) * part;
    let rise = (to[1] - now.body.head).atan2(to[0].hypot(to[2]));
    let pitch = (-rise).clamp(-0.5, 0.5) * part;
    set(out, joint::NECK, pitch * 0.4, yaw * 0.45, 0.0);
    set(out, joint::HEAD, pitch * 0.6, yaw * 0.45, 0.0);
    more(out, joint::SPINE, 0.0, yaw * 0.12);
}

pub fn typing(out: &mut Turns, now: &Moment) {
    let (t, beat) = (now.t, now.around.beat);
    sit(out, now.body, 1.5, 1.5 + now.around.tuck, 0.08);
    let gaze = (t * 0.23 + beat * 2.0).sin();
    set(out, joint::SPINE, 0.09 + now.breath(), 0.02 * gaze, 0.0);
    set(out, joint::NECK, 0.10, 0.05 * gaze, 0.0);
    set(
        out,
        joint::HEAD,
        0.05 + 0.03 * (t * 0.7 + beat).sin(),
        0.06 * gaze,
        0.0,
    );
    hands_on_keys(out, now, now.around.desk, now.around.keys, 0.105);
}

pub fn bench(out: &mut Turns, now: &Moment) {
    stand(out, now, 0.07);
    let turned = 0.05 * (now.t * 0.3 + now.around.beat).sin();
    set(out, joint::NECK, 0.2, turned, 0.0);
    set(out, joint::HEAD, 0.12, 0.0, 0.0);
    hands_on_keys(out, now, now.around.table, now.around.table_keys, 0.13);
}

/// The free hand of someone with a cup, while it says something.
fn free_hand(out: &mut Turns, now: &Moment, speaks: f32) {
    let (t, beat, s) = (now.t, now.around.beat, now.body.scale);
    let joints = [joint::L_SHOULDER, joint::L_ELBOW, joint::L_WRIST];
    let saved = joints.map(|j| out.turn[j]);
    let target = [
        (0.17 + 0.04 * (t * 2.3).sin()) * s,
        now.body.shoulder - (0.33 - 0.05 * (t * 3.1 + beat).sin()) * s,
        (0.24 + 0.04 * (t * 2.7).sin()) * s,
    ];
    let held = reach(now.body, out, 1.0, target, [0.6, -1.0, -0.4]);
    palm(out, held, 1.0, [-0.6, 0.7, 0.2], 0.0);
    for (j, from) in joints.into_iter().zip(saved) {
        out.turn[j] = from.towards(out.turn[j], speaks);
    }
    set(out, joint::L_FINGERS, 0.0, 0.0, -0.25);
}

/// One hand lying on its thigh, for someone seated.
fn hand_on_thigh(out: &mut Turns, now: &Moment, side: f32) {
    let body = now.body;
    let s = body.scale;
    let target = [side * 0.085 * s, body.seat + body.thigh + 0.035, 0.30 * s];
    let held = reach(body, out, side, target, [side, -0.5, -0.7]);
    palm(out, held, side, [0.0, -1.0, 0.0], 0.1);
    set(out, arm(side).fingers, 0.0, 0.0, -side * 0.55);
}

pub fn cup(out: &mut Turns, now: &Moment) {
    let (beat, s) = (now.around.beat, now.body.scale);
    let seated = now.around.seated;
    if seated {
        sit(out, now.body, 1.5, 1.5 + now.around.tuck, 0.08);
        set(out, joint::SPINE, 0.03 + now.breath(), 0.0, 0.0);
    } else {
        stand(out, now, 0.01);
    }
    // The places for the cup are heights of someone standing; they come down with the pelvis.
    let sunk = out.root[1] - now.body.rest[joint::PELVIS][1];
    let sip = pulse(now.t + beat * 3.0, 9.0 + (beat % 3.0), 2.6);
    let shoulder = now.body.shoulder;
    let target = [
        between(-0.13, -0.045, sip) * s,
        between(shoulder - 0.29 * s, now.body.head - 0.075 * s, sip) + sunk,
        between(0.25, 0.135, sip) * s,
    ];
    let held = reach(now.body, out, -1.0, target, [-0.7, -1.0, -0.25]);
    // The thumb's side of the hand looks up; fingers close round the far side of the cup.
    let inwards = unit(cross([0.0, 1.0, 0.0], held.fore));
    palm(out, held, -1.0, inwards, tip(held.fore) * 0.7);
    set(out, joint::R_FINGERS, 0.0, 0.0, 0.50);
    set(out, joint::R_THUMB, 0.0, 0.0, 0.98);
    more(out, joint::HEAD, -0.14 * sip, 0.0);
    out.cup = true;
    out.tilt = sip * 0.55;
    let speaks = now.speaks();
    if seated {
        hand_on_thigh(out, now, 1.0);
    } else if speaks > 0.0 && sip < 0.1 {
        free_hand(out, now, speaks);
    }
    look(out, now, 0.9);
}

/// One hand of someone talking.
fn talking_hand(out: &mut Turns, now: &Moment, side: f32, speaks: f32) {
    let (t, beat, s) = (now.t, now.around.beat, now.body.scale);
    let joints = arm(side);
    let moved = [joints.shoulder, joints.elbow, joints.wrist];
    let saved = moved.map(|j| out.turn[j]);
    let target = [
        side * (0.17 + 0.05 * (t * 2.3 + side).sin()) * s,
        now.body.shoulder - (0.34 - 0.06 * (t * 3.1 + side * 1.3 + beat).sin()) * s,
        (0.25 + 0.05 * (t * 2.7 + side).sin()) * s,
    ];
    let held = reach(now.body, out, side, target, [side * 0.6, -1.0, -0.4]);
    palm(out, held, side, [-side * 0.5, 0.75, 0.2], 0.0);
    for (j, from) in moved.into_iter().zip(saved) {
        out.turn[j] = from.towards(out.turn[j], speaks);
    }
    set(
        out,
        joints.fingers,
        0.0,
        0.0,
        -side * between(0.5, 0.2, speaks),
    );
}

pub fn talk(out: &mut Turns, now: &Moment) {
    stand(out, now, 0.06);
    look(out, now, 0.9);
    let speaks = now.speaks();
    let quick = if speaks > 0.5 { 7.0 } else { 2.2 };
    let nod = 0.05 * (now.t * quick + now.around.beat).sin();
    more(out, joint::HEAD, nod, 0.0);
    if speaks > 0.0 {
        for side in [1.0_f32, -1.0] {
            talking_hand(out, now, side, speaks);
        }
    }
}

/// Standing with the right hand pointing forward.
pub fn point(out: &mut Turns, now: &Moment) {
    let s = now.body.scale;
    stand(out, now, 0.03);
    let target = [0.08 * s, now.body.shoulder - 0.24 * s, 0.62 * s];
    let held = reach(now.body, out, 1.0, target, [1.0, -0.2, -0.4]);
    palm(out, held, 1.0, [0.0, 0.0, 1.0], 0.0);
    set(out, joint::R_FINGERS, 0.0, 0.0, 0.08);
    more(out, joint::HEAD, -0.05, 0.0);
}

/// One hand up.
pub fn ask(out: &mut Turns, now: &Moment) {
    let (t, s, around) = (now.t, now.body.scale, now.around);
    if around.seated {
        sit(out, now.body, 1.5, 1.5 + around.tuck, 0.08);
        set(out, joint::SPINE, 0.02 + now.breath(), 0.0, -0.04);
    } else {
        stand(out, now, 0.0);
    }
    look(out, now, 1.0);
    let shoulder = [
        -now.body.reach,
        now.body.shoulder - now.body.rest[joint::PELVIS][1] + out.root[1],
        0.0,
    ];
    let wave = [(-0.10 + 0.035 * (t * 5.5).sin()) * s, 0.515 * s, 0.07 * s];
    let held = reach(
        now.body,
        out,
        -1.0,
        add(shoulder, wave),
        [-1.0, -0.25, -0.3],
    );
    palm(
        out,
        held,
        -1.0,
        [0.0, 0.0, 1.0],
        0.08 * (t * 5.5 + 1.0).sin(),
    );
    set(out, joint::R_FINGERS, 0.0, 0.0, 0.06);
    if around.seated {
        let target = [0.12, around.desk + 0.062, around.keys - 0.12 * s];
        let resting = reach(now.body, out, 1.0, target, [0.55, -1.0, -0.45]);
        palm(
            out,
            resting,
            1.0,
            [0.0, -1.0, 0.0],
            tip(resting.fore) + 0.12,
        );
        set(out, joint::L_FINGERS, 0.0, 0.0, -0.3);
    }
}

pub fn sleep(out: &mut Turns, now: &Moment) {
    sit(out, now.body, 1.5, 1.25, 0.13);
    let slow = (now.t * 1.1 + now.around.beat).sin() * 0.018;
    out.lid = 0.0;
    set(out, joint::PELVIS, -0.10, 0.0, 0.0);
    set(out, joint::SPINE, 0.34 + slow, 0.04, 0.07);
    set(out, joint::NECK, 0.36, 0.10, 0.08);
    set(out, joint::HEAD, 0.30, 0.12, 0.14);
    for side in [1.0_f32, -1.0] {
        hand_on_thigh(out, now, side);
    }
}

pub fn walk(out: &mut Turns, now: &Moment) {
    let f = now.around.phase;
    let (sin, cos) = f.sin_cos();
    set(out, joint::PELVIS, 0.0, -0.06 * sin, 0.025 * cos);
    set(out, joint::SPINE, 0.045, 0.13 * sin, -0.025 * cos);
    set(out, joint::NECK, 0.0, -0.07 * sin, 0.0);
    for side in [1.0_f32, -1.0] {
        let g = if side > 0.0 { f } else { f + PI };
        let (legs, arms) = (leg(side), arm(side));
        let hip = -0.46 * g.sin() - 0.05;
        let knee = 0.10 + 0.95 * (g + 0.25).cos().max(0.0).powi(2);
        set(out, legs.hip, hip, 0.0, side * 0.02);
        set(out, legs.knee, knee, 0.0, 0.0);
        set(out, legs.ankle, -(hip + knee) * 0.75, 0.0, 0.0);
        set(out, arms.shoulder, 0.40 * g.sin() + 0.03, 0.0, side * 0.10);
        set(out, arms.elbow, -(0.30 - 0.17 * g.sin()), 0.0, 0.0);
        set(out, arms.fingers, 0.0, 0.0, -side * 0.55);
    }
    // The lower foot stays on the floor.
    let stood = stance(now.body, out);
    let low = stood.at[joint::L_ANKLE][1].min(stood.at[joint::R_ANKLE][1]);
    out.root[1] += now.body.rest[joint::L_ANKLE][1] - low;
}

/// Seated with nothing to do, looking slowly about.
pub fn rest(out: &mut Turns, now: &Moment) {
    let (t, beat) = (now.t, now.around.beat);
    sit(out, now.body, 1.5, 1.5 + now.around.tuck, 0.08);
    let glance = 0.10 * (t * 0.31 + beat * 2.0).sin();
    set(
        out,
        joint::SPINE,
        0.03 + now.breath(),
        0.03 * (t * 0.4 + beat).sin(),
        0.0,
    );
    set(out, joint::NECK, 0.02, glance, 0.0);
    set(out, joint::HEAD, 0.0, glance, 0.0);
    for side in [1.0_f32, -1.0] {
        hand_on_thigh(out, now, side);
    }
    look(out, now, 0.6);
}

/// Seated, both arms up over the head and the back hollow, as after a long piece of work.
pub fn stretch(out: &mut Turns, now: &Moment) {
    let (t, beat, s) = (now.t, now.around.beat, now.body.scale);
    sit(out, now.body, 1.45, 1.35 + now.around.tuck, 0.1);
    let pull = (t * 1.2 + beat).sin();
    set(out, joint::SPINE, -0.12 + now.breath(), 0.0, 0.04 * pull);
    set(out, joint::NECK, -0.10, 0.0, 0.0);
    set(out, joint::HEAD, -0.14, 0.0, 0.02 * pull);
    let shoulder = now.body.shoulder - now.body.rest[joint::PELVIS][1] + out.root[1];
    for side in [1.0_f32, -1.0] {
        let target = [
            side * (0.15 + 0.02 * pull) * s,
            shoulder + (0.47 + 0.02 * pull * side) * s,
            -0.05 * s,
        ];
        let held = reach(now.body, out, side, target, [side, -0.2, -0.35]);
        palm(out, held, side, [0.0, 0.0, 1.0], -0.25);
        set(out, arm(side).fingers, 0.0, 0.0, -side * 0.08);
    }
}

/// Standing before a board with the right hand up at a card.
pub fn reach_up(out: &mut Turns, now: &Moment) {
    let s = now.body.scale;
    stand(out, now, 0.03);
    let high = now.around.reach.min(now.body.shoulder + 0.45 * s);
    let target = [-now.body.reach, high, 0.55 * s];
    let held = reach(now.body, out, -1.0, target, [-0.7, -1.0, -0.25]);
    palm(out, held, -1.0, [0.0, 0.0, 1.0], 0.0);
    set(out, joint::R_FINGERS, 0.0, 0.0, 0.10);
    more(out, joint::HEAD, -0.08, 0.0);
}
