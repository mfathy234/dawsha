//! The measures of one figure: sizes, colours, joints at rest and the shape of the trunk.

use super::super::blocks::mix;
use super::super::math::V3;
use super::body::{arm, joint, leg, Spec, JOINTS};
use super::calc::{between, table};
use super::mesh::Bind;

pub struct Fit<'a> {
    pub spec: &'a Spec,
    /// The height against the usual 1.75 m.
    pub s: f32,
    /// The thickness of the limbs.
    pub limb: f32,
    pub hand: f32,
    pub head: f32,
    pub head_high: f32,
    pub chin: f32,
    pub shoulder_y: f32,
    pub neck_y: f32,
    pub reach: f32,
    pub wide: f32,
    pub deep: f32,
    pub shade: u32,
    pub warm: u32,
    /// What covers the trunk: the jacket, or else the shirt.
    pub cover: u32,
    pub rest: [V3; JOINTS],
    /// Height, half width, half depth and centre of the trunk, from the foot up.
    pub rows: Vec<[f32; 4]>,
}

fn rest(spec: &Spec, s: f32, head: f32, reach: f32, hand: f32) -> [V3; JOINTS] {
    let neck = spec.height - 0.195 * head;
    let hip_x = 0.088 * s * spec.hips;
    let mut at = [[0.0; 3]; JOINTS];
    at[joint::PELVIS] = [0.0, 0.95 * s, 0.0];
    at[joint::SPINE] = [0.0, 1.10 * s, 0.0];
    at[joint::NECK] = [0.0, neck - 0.085 * s, -0.012 * s];
    at[joint::HEAD] = [0.0, neck, -0.004 * s];
    at[joint::LIDS] = at[joint::HEAD];
    for side in [1.0, -1.0] {
        let (a, l) = (arm(side), leg(side));
        at[a.shoulder] = [side * reach, 1.415 * s, 0.0];
        at[a.elbow] = [side * reach, 1.125 * s, 0.0];
        at[a.wrist] = [side * reach, 0.865 * s, 0.0];
        at[a.fingers] = [side * reach, 0.865 * s - 0.078 * s, 0.0];
        at[a.thumb] = [
            side * (reach - 0.006 * hand),
            0.865 * s - 0.032 * s,
            0.026 * hand,
        ];
        at[l.hip] = [side * hip_x, 0.93 * s, 0.0];
        at[l.knee] = [side * hip_x, 0.50 * s, 0.0];
        at[l.ankle] = [side * hip_x, 0.085 * s, 0.0];
    }
    at
}

/// The trunk. Its top is one slope from the neck out to the shoulder joint.
fn trunk_rows(spec: &Spec, s: f32, reach: f32, neck_y: f32) -> Vec<[f32; 4]> {
    let (hips, belly) = (spec.hips, spec.belly);
    let wide = s * (0.72 + 0.28 * spec.build);
    let deep = s * (0.55 + 0.45 * spec.build);
    let mut rows = vec![
        [0.815, 0.172 * hips, 0.122, 0.004],
        [0.93, 0.170 * hips, 0.124, 0.004],
        [1.03, 0.150, 0.118 + belly * 0.7, 0.006 + belly * 0.5],
        [1.10, 0.145, 0.114 + belly, 0.008 + belly * 0.7],
        [1.20, 0.152, 0.118 + belly * 0.6, 0.009 + belly * 0.4],
        [1.30, 0.160 * spec.shoulders, 0.124, 0.010],
        [1.37, 0.166 * spec.shoulders, 0.118, 0.005],
    ];
    if spec.jacket.is_none() {
        let mut bare = vec![
            [0.955, 0.160 * hips, 0.118, 0.004],
            [0.99, 0.156 * hips, 0.116, 0.004],
        ];
        bare.extend(
            rows[2..]
                .iter()
                .map(|r| [r[0], r[1] * 0.95, r[2] * 0.94, r[3]]),
        );
        rows = bare;
    }
    for r in &mut rows {
        *r = [r[0] * s, r[1] * wide, r[2] * deep, r[3] * s];
    }
    let top = 1.415 * s;
    rows.extend([
        [top, reach - 0.002 * s, 0.100 * deep, -0.001 * s],
        [top + 0.014 * s, reach - 0.008 * s, 0.088 * deep, -0.004 * s],
        [neck_y + 0.012 * s, 0.064 * s, 0.064 * s, -0.011 * s],
        [neck_y + 0.0126 * s, 0.064 * s, 0.064 * s, -0.011 * s],
    ]);
    rows
}

impl<'a> Fit<'a> {
    pub fn new(spec: &'a Spec) -> Self {
        let s = spec.height / 1.75;
        let build = spec.build;
        let head = s.sqrt();
        let head_high = 0.23 * head;
        let reach = 0.186 * s * spec.shoulders * (0.75 + 0.25 * build);
        let hand = s * (0.92 + 0.08 * build);
        let rest = rest(spec, s, head, reach, hand);
        let neck_y = rest[joint::NECK][1];
        Self {
            spec,
            s,
            limb: s * (0.55 + 0.45 * build),
            hand,
            head,
            head_high,
            chin: spec.height - head_high,
            shoulder_y: 1.415 * s,
            neck_y,
            reach,
            wide: s * (0.72 + 0.28 * build),
            deep: s * (0.55 + 0.45 * build),
            shade: mix(spec.skin, 0x4a_2018, 0.6),
            warm: mix(spec.skin, 0xc4_564e, 0.55),
            cover: spec.jacket.unwrap_or(spec.shirt),
            rest,
            rows: trunk_rows(spec, s, reach, neck_y),
        }
    }

    /// A point on the front of the trunk, `off` in front of it.
    pub fn front(&self, x: f32, y: f32, off: f32) -> V3 {
        const STEP: f32 = 0.004;
        // Which way the cloth faces there, so that a layer stands off it and not only before it.
        let lean = |a: f32, b: f32| ((a - b) / (2.0 * STEP)).clamp(-1.6, 1.6);
        let across = lean(self.depth(x + STEP, y), self.depth(x - STEP, y));
        let up = lean(self.depth(x, y + STEP), self.depth(x, y - STEP));
        let long = (1.0 + across * across + up * up).sqrt();
        [
            x - across / long * off,
            y - up / long * off,
            self.depth(x, y) + off / long,
        ]
    }

    /// How far forward the front of the trunk is.
    fn depth(&self, x: f32, y: f32) -> f32 {
        let wide = table(&self.rows, y, 1);
        let deep = table(&self.rows, y, 2);
        let middle = table(&self.rows, y, 3);
        let u = (x.abs() / wide).clamp(0.0, 0.92);
        middle + deep * (1.0 - u.powf(2.5)).powf(1.0 / 2.5)
    }

    /// The height of the shoulder's slope, `x` from the middle.
    pub fn slope(&self, x: f32) -> f32 {
        let s = self.s;
        let part = ((x.abs() - 0.064 * s) / (self.reach - 0.072 * s)).clamp(0.0, 1.2);
        between(self.neck_y + 0.012 * s, self.shoulder_y + 0.014 * s, part)
    }

    /// Where the opening at the front begins, low down.
    pub fn opening_foot(&self) -> f32 {
        let at = if self.spec.jacket.is_some() {
            1.205
        } else {
            1.30
        };
        at * self.s
    }

    /// Half the width of the opening at the height `y`.
    pub fn opening(&self, y: f32) -> f32 {
        let foot = self.opening_foot();
        let top = self.neck_y + 0.011 * self.s;
        0.060 * self.s * ((y - foot) / (top - foot)).clamp(0.0, 1.0).powf(0.9)
    }

    pub fn waist(&self) -> Bind {
        Bind::Waist {
            from: 0.98 * self.s,
            to: 1.17 * self.s,
        }
    }
}
