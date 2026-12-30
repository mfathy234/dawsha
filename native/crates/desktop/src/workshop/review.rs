//! Everybody called into the person's office: in which order they step up, and where each of them stands. It is only
//! for show: no session is told of it.

use super::facts::{Room, Worker};
use crate::frame::model::State;

/// The middle of the step before the desk, for the one whose turn it is, and how high it is.
pub const STEP: (f32, f32) = (-98.0, 75.0);
const HIGH: f32 = 4.8;
/// How many stand in one row, how far apart, and how far one row stands behind the other.
const ROW: usize = 7;
const BESIDE: f32 = 15.5;
const BEHIND: f32 = 19.0;
const FIRST: f32 = -66.0;

/// The agents that were called, those that need the person first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Review {
    pub order: Vec<u64>,
    /// Whose turn it is; None until everybody is there.
    pub turn: Option<usize>,
    /// Those who had finished when they were called. They count as finished here also once the person has seen them.
    finished: Vec<u64>,
}

fn rank(worker: &Worker) -> u8 {
    match worker.state {
        _ if worker.limited => 4,
        State::Needs => 0,
        State::Done => 1,
        State::Working => 2,
        State::Idle | State::Exited => 3,
    }
}

impl Review {
    /// Calls everybody who has a desk. None when nobody is in.
    pub fn call(rooms: &[Room]) -> Option<Self> {
        let mut all: Vec<&Worker> = rooms.iter().flat_map(|room| &room.desks).collect();
        all.sort_by_key(|worker| rank(worker));
        let done = all.iter().filter(|worker| worker.state == State::Done);
        let review = Self {
            finished: done.map(|worker| worker.id).collect(),
            order: all.iter().map(|worker| worker.id).collect(),
            turn: None,
        };
        (!review.order.is_empty()).then_some(review)
    }

    pub fn now(&self) -> Option<u64> {
        self.order.get(self.turn?).copied()
    }

    /// What the state of a session is called here.
    pub fn state(&self, session: u64, state: State) -> State {
        if state == State::Idle && self.finished.contains(&session) {
            State::Done
        } else {
            state
        }
    }

    /// Lets go of the sessions that ended. The turn stays with the one who has it, or goes to the next.
    pub fn keep(&mut self, open: impl Fn(u64) -> bool) {
        let before = |at: usize| self.order[..at].iter().filter(|id| open(**id)).count();
        let turn = self.turn.map(|at| before(at.min(self.order.len())));
        self.order.retain(|id| open(*id));
        self.turn = turn.map(|at| at.min(self.order.len().saturating_sub(1)));
    }
}

/// Where the one at `at` of `count` stands: the first in the middle, the others beside them in a shallow bow, and the
/// eighth begins a row behind.
pub fn place(at: usize, count: usize) -> (f32, f32) {
    let (row, at) = (at / ROW, at % ROW);
    let held = (count - (row * ROW).min(count)).min(ROW);
    let side = at.div_ceil(2) as f32 * if at % 2 == 0 { -1.0 } else { 1.0 };
    let half = if held % 2 == 0 { BESIDE / 2.0 } else { 0.0 };
    // Those behind look out between those before them.
    let between = if row % 2 == 1 && held % 2 == 1 {
        BESIDE / 2.0
    } else {
        0.0
    };
    let across = side * BESIDE - half + between;
    let x = FIRST + row as f32 * BEHIND - across.abs() * 0.18;
    (x, STEP.1 + across)
}

/// Where a helper stands: behind the one it works for.
pub fn behind((x, z): (f32, f32), at: usize) -> (f32, f32) {
    let (back, side) = [(13.0, 0.0), (15.0, -8.0), (15.0, 8.0)][at.min(2)];
    (x + back, z + side)
}

/// How high the floor is here: they climb the step on the way to it.
pub fn floor(x: f32, z: f32) -> f32 {
    if (z - STEP.1).abs() > 9.0 {
        return 0.0;
    }
    let up = ((STEP.0 + 12.0 - x) / 5.0).clamp(0.0, 1.0);
    up * up * (3.0 - 2.0 * up) * HIGH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_a_place_of_their_own_in_the_office() {
        for count in 1..=16 {
            let places: Vec<_> = (0..count).map(|at| place(at, count)).collect();
            for (i, a) in places.iter().enumerate() {
                assert!((-85.0..-22.0).contains(&a.0), "{a:?} of {count}");
                assert!((20.0..130.0).contains(&a.1), "{a:?} of {count}");
                for b in &places[i + 1..] {
                    assert!((a.0 - b.0).hypot(a.1 - b.1) > 14.0, "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_turn_stays_with_its_agent_when_another_one_ends() {
        let mut review = Review {
            order: vec![1, 2, 3],
            turn: Some(1),
            finished: vec![2],
        };
        review.keep(|id| id != 1);
        assert_eq!(review.now(), Some(2));
        assert_eq!(review.state(2, State::Idle), State::Done);
        // Its own ends: the next one steps up.
        review.keep(|id| id == 3);
        assert_eq!(review.now(), Some(3));
        review.keep(|_| false);
        assert_eq!(review.now(), None);
    }
}
