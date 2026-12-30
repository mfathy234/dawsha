//! Who a figure is, its joints, and the figure built from that.

use super::super::math::V3;
use super::fit::Fit;
use super::mesh::{Mesh, Shape};
use super::{clothes, head, limbs, wear};

pub const JOINTS: usize = 23;

/// Indexes of the joints. +x is the figure's left.
pub mod joint {
    pub const PELVIS: usize = 0;
    pub const SPINE: usize = 1;
    pub const NECK: usize = 2;
    pub const HEAD: usize = 3;
    pub const L_SHOULDER: usize = 4;
    pub const L_ELBOW: usize = 5;
    pub const L_WRIST: usize = 6;
    pub const L_FINGERS: usize = 7;
    pub const R_SHOULDER: usize = 8;
    pub const R_ELBOW: usize = 9;
    pub const R_WRIST: usize = 10;
    pub const R_FINGERS: usize = 11;
    pub const L_HIP: usize = 12;
    pub const L_KNEE: usize = 13;
    pub const L_ANKLE: usize = 14;
    pub const R_HIP: usize = 15;
    pub const R_KNEE: usize = 16;
    pub const R_ANKLE: usize = 17;
    pub const LIDS: usize = 18;
    pub const L_THUMB: usize = 19;
    pub const R_THUMB: usize = 20;
    /// The outer half of the four fingers.
    pub const L_TIPS: usize = 21;
    pub const R_TIPS: usize = 22;

    /// The joint each one hangs from. A parent always comes before its child.
    pub const PARENT: [Option<usize>; super::JOINTS] = [
        None,
        Some(PELVIS),
        Some(SPINE),
        Some(NECK),
        Some(SPINE),
        Some(L_SHOULDER),
        Some(L_ELBOW),
        Some(L_WRIST),
        Some(SPINE),
        Some(R_SHOULDER),
        Some(R_ELBOW),
        Some(R_WRIST),
        Some(PELVIS),
        Some(L_HIP),
        Some(L_KNEE),
        Some(PELVIS),
        Some(R_HIP),
        Some(R_KNEE),
        Some(HEAD),
        Some(L_WRIST),
        Some(R_WRIST),
        Some(L_FINGERS),
        Some(R_FINGERS),
    ];
}

/// The joints of one arm.
#[derive(Debug, Clone, Copy)]
pub struct Arm {
    pub shoulder: usize,
    pub elbow: usize,
    pub wrist: usize,
    pub fingers: usize,
    pub thumb: usize,
    pub tips: usize,
}

/// The joints of one leg.
#[derive(Debug, Clone, Copy)]
pub struct Leg {
    pub hip: usize,
    pub knee: usize,
    pub ankle: usize,
}

/// The arm on `side`: 1 is the left, -1 the right.
pub fn arm(side: f32) -> Arm {
    if side > 0.0 {
        Arm {
            shoulder: joint::L_SHOULDER,
            elbow: joint::L_ELBOW,
            wrist: joint::L_WRIST,
            fingers: joint::L_FINGERS,
            thumb: joint::L_THUMB,
            tips: joint::L_TIPS,
        }
    } else {
        Arm {
            shoulder: joint::R_SHOULDER,
            elbow: joint::R_ELBOW,
            wrist: joint::R_WRIST,
            fingers: joint::R_FINGERS,
            thumb: joint::R_THUMB,
            tips: joint::R_TIPS,
        }
    }
}

pub fn leg(side: f32) -> Leg {
    if side > 0.0 {
        Leg {
            hip: joint::L_HIP,
            knee: joint::L_KNEE,
            ankle: joint::L_ANKLE,
        }
    } else {
        Leg {
            hip: joint::R_HIP,
            knee: joint::R_KNEE,
            ankle: joint::R_ANKLE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Agent {
    Claude,
    Codex,
    Antigravity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hair {
    Short,
    Crop,
    Part,
    Balding,
    Bun,
    Curly,
    Bob,
}

/// How one person looks. Colours are `0xrrggbb`.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub height: f32,
    pub build: f32,
    pub shoulders: f32,
    pub hips: f32,
    pub belly: f32,
    pub jaw: f32,
    pub skin: u32,
    pub hair: Hair,
    pub hair_color: u32,
    pub jacket: Option<u32>,
    pub shirt: u32,
    pub trousers: u32,
    pub shoes: u32,
    pub tie: bool,
    pub rolled: bool,
    pub agent: Agent,
}

/// One built figure: its surface, its joints at rest and the sizes a pose needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub mesh: Mesh,
    pub rest: [V3; JOINTS],
    pub scale: f32,
    /// Shoulder to elbow.
    pub upper: f32,
    /// Elbow to wrist.
    pub fore: f32,
    /// The height of the pelvis when seated.
    pub seat: f32,
    pub thigh: f32,
    pub shoulder: f32,
    pub head: f32,
    /// From the middle to a shoulder.
    pub reach: f32,
    pub tall: f32,
}

pub fn build(spec: &Spec) -> Body {
    let fit = Fit::new(spec);
    let mut shape = Shape::default();
    clothes::trunk(&mut shape, &fit);
    clothes::hips(&mut shape, &fit);
    if let Some(jacket) = spec.jacket {
        clothes::front(&mut shape, &fit, jacket);
    }
    clothes::collar(&mut shape, &fit);
    if spec.tie {
        wear::tie(&mut shape, &fit);
    }
    wear::lanyard(&mut shape, &fit);
    wear::badge(&mut shape, &fit);
    for side in [1.0, -1.0] {
        limbs::arm_and_hand(&mut shape, &fit, side);
    }
    for side in [1.0, -1.0] {
        limbs::leg_and_shoe(&mut shape, &fit, side);
    }
    limbs::neck(&mut shape, &fit);
    head::build(&mut shape, &fit);
    let rest = fit.rest;
    let height = |joint: usize| rest[joint][1];
    Body {
        mesh: shape.finish(),
        rest,
        scale: fit.s,
        upper: height(joint::L_SHOULDER) - height(joint::L_ELBOW),
        fore: height(joint::L_ELBOW) - height(joint::L_WRIST),
        seat: height(joint::L_KNEE) + 0.012 * fit.s,
        thigh: 0.078 * fit.limb,
        shoulder: height(joint::L_SHOULDER),
        head: height(joint::HEAD),
        reach: fit.reach,
        tall: spec.height,
    }
}
