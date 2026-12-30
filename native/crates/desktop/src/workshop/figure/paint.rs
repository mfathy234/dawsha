//! Which joints carry a point, and the soft folds that are painted instead of modelled.

use super::super::blocks::mix;
use super::super::math::V3;
use super::body::joint;
use super::calc::{bump, smooth};
use super::mesh::Bind;

/// A little darker for `by` above 0, lighter below.
pub fn tone(color: u32, by: f32) -> u32 {
    if by >= 0.0 {
        mix(color, 0x0b_0d10, by)
    } else {
        mix(color, 0xff_ffff, -by)
    }
}

impl Bind {
    pub fn at(self, p: V3) -> [f32; 3] {
        match self {
            Self::One(joints) => joints,
            Self::Hinge {
                upper,
                lower,
                at,
                half,
            } => {
                if p[1] >= at + half {
                    [upper as f32, upper as f32, 1.0]
                } else if p[1] <= at - half {
                    [lower as f32, lower as f32, 1.0]
                } else {
                    let share = (p[1] - (at - half)) / (half * 2.0);
                    [upper as f32, lower as f32, share]
                }
            }
            Self::Waist { from, to } => [
                joint::SPINE as f32,
                joint::PELVIS as f32,
                smooth(from, to, p[1]),
            ],
        }
    }
}

/// How a ring of a tube colours its points.
pub enum Paint {
    Plain,
    /// Folds on the chest and back, for a figure of scale `s`.
    Chest {
        s: f32,
    },
    /// The top of the trunk, open at the throat onto `under`.
    Throat {
        s: f32,
        under: u32,
    },
    Sleeve {
        s: f32,
        elbow: f32,
        skin: u32,
    },
    Trousers {
        s: f32,
        hip: f32,
        knee: f32,
        ankle: f32,
    },
    /// One colour for each point, already worked out.
    Given(Vec<u32>),
}

fn chest(s: f32, p: V3) -> f32 {
    let x = p[0].abs();
    if p[2] > 0.0 {
        0.10 * bump(x, 0.11 * s, 0.03 * s) * bump(p[1], 1.10 * s, 0.04 * s)
            - 0.05 * bump(x, 0.067 * s, 0.03 * s) * bump(p[1], 1.20 * s, 0.04 * s)
    } else {
        0.07 * bump(p[0], 0.0, 0.05 * s) * bump(p[1], 1.12 * s, 0.07 * s)
    }
}

impl Paint {
    /// The colour of point `k` at `p`, in a band of `color`.
    pub fn color(&self, p: V3, k: usize, color: u32) -> u32 {
        match *self {
            Self::Plain => color,
            Self::Chest { s } => tone(color, chest(s, p)),
            Self::Throat { s, under } => {
                if p[0].abs() < 0.035 * s && p[2] > 0.0 {
                    under
                } else {
                    color
                }
            }
            Self::Sleeve { s, elbow, skin } => {
                if color == skin {
                    return color;
                }
                let fold = if p[2] > 0.0 {
                    0.11 * bump(p[1], elbow + 0.005 * s, 0.035 * s)
                } else {
                    0.05 * bump(p[1], elbow - 0.10 * s, 0.04 * s)
                };
                tone(color, fold)
            }
            Self::Trousers {
                s,
                hip,
                knee,
                ankle,
            } => {
                let crease = if k == 0 { -0.07 } else { 0.0 };
                let fold = if p[2] < 0.0 {
                    0.10 * bump(p[1], knee - 0.02 * s, 0.05 * s)
                } else {
                    0.09 * bump(p[1], ankle + 0.08 * s, 0.035 * s)
                        + 0.06 * bump(p[1], hip - 0.02 * s, 0.04 * s)
                };
                tone(color, crease + fold)
            }
            Self::Given(ref colors) => colors[k],
        }
    }
}
