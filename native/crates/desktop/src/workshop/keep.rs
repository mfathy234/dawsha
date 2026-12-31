//! Where the person stands after the building was built again: where they stood, in the room they stood in.

use super::building::{Plan, Spot};
use std::f32::consts::PI;

/// How far round the old place a free one is looked for, in rings this far apart with this many places each.
const RINGS: u8 = 60;
const APART: f32 = 3.0;
const ROUND: u8 = 24;

/// Which room stands at a spot, however the rooms shift: a planning room by its run, another by its place in the
/// list. A lounge is nobody's.
fn name(spot: &Spot, runs: &[u64]) -> Option<(bool, u64)> {
    let run = spot.board.and_then(|at| runs.get(at));
    let room = spot.room.map(|at| (false, at as u64));
    run.map(|run| (true, *run)).or(room)
}

/// The free place nearest to `x` and `z`, itself where nothing stands there.
fn nearest(plan: &Plan, (x, z): (f32, f32)) -> Option<(f32, f32)> {
    if plan.is_free(x, z) {
        return Some((x, z));
    }
    (1..=RINGS).find_map(|ring| {
        let far = f32::from(ring) * APART;
        let mut round = (0..ROUND).map(|step| {
            let (s, c) = (f32::from(step) * 2.0 * PI / f32::from(ROUND)).sin_cos();
            (x + s * far, z + c * far)
        });
        round.find(|(x, z)| plan.is_free(*x, *z))
    })
}

/// Where somebody who stood at `at` in the building that `was` stands in the one that is `now`: at the same place of
/// the same room, also when the room moved, or at the nearest free place when the room is gone or something stands
/// there. Each building comes with the runs of its planning rooms.
pub fn place(was: (&Plan, &[u64]), now: (&Plan, &[u64]), at: (f32, f32)) -> Option<(f32, f32)> {
    let moved = was.0.spot_at(at.0, at.1).and_then(|from| {
        let name = name(from, was.1)?;
        let mut spots = now.0.spots.iter();
        let to = spots.find(|to| self::name(to, now.1) == Some(name))?;
        Some((at.0 + to.x - from.x, at.1 + to.z - from.z))
    });
    nearest(now.0, moved.unwrap_or(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workshop::looks::style;
    use crate::workshop::planning;
    use crate::workshop::Decor;

    #[test]
    fn the_person_keeps_their_place_when_a_run_opens_or_ends() {
        for decor in Decor::ALL {
            let look = style(decor);
            let before = Plan::with_boards(2, 1, look);
            let after = Plan::with_boards(2, 2, look);
            let room = |plan: &Plan, at: usize| {
                let mut spots = plan.spots.iter();
                let spot = spots.find(|spot| spot.board == Some(at));
                *spot.expect("the run has a room")
            };
            // A second run opens before the first: its room moves, and the person with it.
            let stood = planning::stand(room(&before, 0).x, room(&before, 0).z, false).at;
            let then = place((&before, &[7]), (&after, &[9, 7]), stood);
            let moved = room(&after, 1);
            assert_eq!(then, Some(planning::stand(moved.x, moved.z, false).at));
            assert_eq!(after.board_at(then.unwrap_or_default().0, 30.0), Some(1));

            // In the corridor nothing moves them.
            assert_eq!(
                place((&before, &[7]), (&after, &[9, 7]), (40.0, 72.0)),
                Some((40.0, 72.0))
            );

            // Their run ends: they stand as near as there is room, never at the door of the office.
            let gone = Plan::with_boards(2, 0, look);
            let at = place((&before, &[7]), (&gone, &[]), stood);
            let (x, z) = at.expect("there is a free place");
            assert!(gone.is_free(x, z), "{decor:?}");
            assert!((x - stood.0).hypot(z - stood.1) < 40.0, "{decor:?}");
        }
    }
}
