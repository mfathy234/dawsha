//! What a figure is doing, the turns of its joints, and where that puts them.

use super::super::math::{dot, lerp, V3};
use super::body::{joint, Body, JOINTS};
use super::calc::{add, between, scale, sub};
use super::poses::{self, Moment};
use super::turn::Turn;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Act {
    #[default]
    Stand,
    Type,
    Bench,
    Cup,
    Talk,
    Point,
    Ask,
    Sleep,
    Walk,
    /// Seated with nothing to do.
    Rest,
    /// Seated, with both arms stretched over the head.
    Stretch,
    /// Standing, with the right hand up at a board.
    Reach,
}

/// What a pose needs to know of the place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Around {
    /// The height of the desk and how far forward its keys lie.
    pub desk: f32,
    pub keys: f32,
    /// The same for the standing table.
    pub table: f32,
    pub table_keys: f32,
    pub seated: bool,
    /// The walk's clock.
    pub phase: f32,
    /// What to look at, from the figure's feet and in its own axes.
    pub look: Option<V3>,
    pub tuck: f32,
    /// Its own offset, so that no two move together.
    pub beat: f32,
    /// How much it speaks now, when it takes turns with another; none speaks as it likes.
    pub says: Option<f32>,
    /// How high the hand reaches at a board.
    pub reach: f32,
}

/// Each joint's turn against its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turns {
    pub root: V3,
    pub turn: [Turn; JOINTS],
    /// 1 with the eyes open, 0 with them shut.
    pub lid: f32,
    pub cup: bool,
    pub tilt: f32,
}

/// Where every joint is and how it is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stance {
    pub at: [V3; JOINTS],
    pub turn: [Turn; JOINTS],
}

pub fn solve(body: &Body, act: Act, time: f32, around: &Around) -> Turns {
    let blinks = (time * 0.23 + around.beat * 0.37) % 1.0 < 0.03;
    let mut out = Turns {
        root: [0.0, body.rest[joint::PELVIS][1], 0.0],
        turn: [Turn::NONE; JOINTS],
        lid: if blinks { 0.0 } else { 1.0 },
        cup: false,
        tilt: 0.0,
    };
    let now = Moment {
        body,
        around,
        t: time,
    };
    match act {
        Act::Stand => poses::stand(&mut out, &now, 0.02),
        Act::Type => poses::typing(&mut out, &now),
        Act::Bench => poses::bench(&mut out, &now),
        Act::Cup => poses::cup(&mut out, &now),
        Act::Talk => poses::talk(&mut out, &now),
        Act::Point => poses::point(&mut out, &now),
        Act::Ask => poses::ask(&mut out, &now),
        Act::Sleep => poses::sleep(&mut out, &now),
        Act::Walk => poses::walk(&mut out, &now),
        Act::Rest => poses::rest(&mut out, &now),
        Act::Stretch => poses::stretch(&mut out, &now),
        Act::Reach => poses::reach_up(&mut out, &now),
    }
    // The outer half of the fingers bends on as the knuckles do.
    for (fingers, tips) in [
        (joint::L_FINGERS, joint::L_TIPS),
        (joint::R_FINGERS, joint::R_TIPS),
    ] {
        out.turn[tips] = Turn::NONE.towards(out.turn[fingers], 0.8);
    }
    out
}

/// `part` of the way from one set of turns to another.
pub fn blend(from: &Turns, to: &Turns, part: f32) -> Turns {
    Turns {
        root: lerp(from.root, to.root, part),
        turn: std::array::from_fn(|i| from.turn[i].towards(to.turn[i], part)),
        lid: between(from.lid, to.lid, part),
        cup: if part > 0.5 { to.cup } else { from.cup },
        tilt: between(from.tilt, to.tilt, part),
    }
}

pub fn stance(body: &Body, turns: &Turns) -> Stance {
    let mut at = [turns.root; JOINTS];
    let mut turn = turns.turn;
    for (j, parent) in joint::PARENT.iter().enumerate() {
        let Some(p) = *parent else {
            continue;
        };
        let offset = if j == joint::LIDS {
            [0.0, 0.006 * turns.lid, -0.03 * turns.lid]
        } else {
            sub(body.rest[j], body.rest[p])
        };
        at[j] = add(turn[p].apply(offset), at[p]);
        turn[j] = turn[p].then(turns.turn[j]);
    }
    Stance { at, turn }
}

/// For each joint three rows of four: the turn, and in the fourth column where the joint is minus its turned rest place.
/// A point p of the rest pose goes to rows * (p, 1).
pub fn joints(body: &Body, stance: &Stance) -> [[f32; 12]; JOINTS] {
    std::array::from_fn(|j| {
        let rows = stance.turn[j].rows();
        let rest = body.rest[j];
        std::array::from_fn(|i| {
            let (row, column) = (i / 4, i % 4);
            if column < 3 {
                rows[row][column]
            } else {
                stance.at[j][row] - dot(rows[row], rest)
            }
        })
    })
}

/// Where the middle of the cup is, held in the right hand.
pub fn cup_at(body: &Body, stance: &Stance) -> V3 {
    // Towards the palm, along the hand and towards the thumb.
    let grip = scale([0.060, -0.090, 0.020], body.scale);
    add(
        stance.at[joint::R_WRIST],
        stance.turn[joint::R_WRIST].apply(grip),
    )
}
