//! The foam darts of the toy pistol: they fly to whoever stands under the dot, or stick to what is behind.

use super::blocks::{Blocks, Place, Size};
use super::camera::Camera;
use super::facts::Who;
use super::math::{cross, dot, unit, V3};

/// How far a dart flies in a second, and how far at most.
const SPEED: f32 = 420.0;
const FAR: f32 = 320.0;
/// How near the middle of somebody it has to pass.
const WIDE: f32 = 10.0;
const SMALL: f32 = 6.0;
/// Darts that stick; the oldest makes room.
const STUCK: usize = 24;
/// A dart this far off is drawn at its own size, and one further off larger, or it would be a speck on the wall.
const PLAIN: f32 = 30.0;
const LARGEST: f32 = 4.0;
/// Where it leaves the pistol: ahead of the eyes, to the right and below them.
const MUZZLE: V3 = [6.0, 2.0, -1.2];

/// By the tip of the dart, which flies backwards along its own depth.
const DART: [(Size, u32); 2] = [
    ([-0.35, -0.35, 0.5, 0.7, 0.7, 2.6], 0x3f_8fe0),
    ([-0.5, -0.5, 0.0, 1.0, 1.0, 0.7], 0xff_7a2f),
];

#[derive(Debug, Clone, Copy)]
struct Dart {
    from: V3,
    to: V3,
    /// Seconds it has flown, and how many it needs.
    age: f32,
    long: f32,
    who: Option<Who>,
    /// Whether it ends at something it can stick to.
    sticks: bool,
}

#[derive(Debug, Default)]
pub struct Darts {
    flying: Vec<Dart>,
    stuck: Vec<Dart>,
}

/// How far along `ahead` the first of these plain, straight blocks is met.
fn wall(blocks: &Blocks, eye: V3, ahead: V3) -> Option<f32> {
    let each = blocks.0.as_chunks::<{ super::blocks::NUMBERS }>().0;
    let met = each.iter().filter_map(|b| {
        let turned = [b[1], b[2], b[4], b[6], b[8], b[9]];
        if turned.iter().any(|part| part.abs() > 0.01) {
            return None;
        }
        let (mut near, mut far) = (0.0_f32, f32::INFINITY);
        for (i, long) in [b[0], b[5], b[10]].into_iter().enumerate() {
            let start = b[i * 4 + 3];
            let (low, high) = (start.min(start + long), start.max(start + long));
            if ahead[i].abs() < 1e-5 {
                if eye[i] < low || eye[i] > high {
                    return None;
                }
                continue;
            }
            let (a, z) = ((low - eye[i]) / ahead[i], (high - eye[i]) / ahead[i]);
            (near, far) = (near.max(a.min(z)), far.min(a.max(z)));
        }
        // What the eyes are inside of is not in the way.
        (near > 0.0 && near <= far).then_some(near)
    });
    met.reduce(f32::min)
}

impl Darts {
    /// Fires at what is in the middle of the picture. Mar3y is never among `people`.
    pub fn fire(&mut self, camera: &Camera, walls: &[&Blocks], people: &[(Who, V3)]) {
        let (eye, ahead) = camera.aim();
        let met = walls.iter().filter_map(|blocks| wall(blocks, eye, ahead));
        let end = met.reduce(f32::min).filter(|far| *far < FAR);
        let most = end.unwrap_or(FAR);
        let hit = people
            .iter()
            .filter_map(|(who, at)| {
                let to = [0, 1, 2].map(|i| at[i] - eye[i]);
                let along = dot(to, ahead);
                let aside = (dot(to, to) - along * along).max(0.0).sqrt();
                let wide = if who.helper.is_some() { SMALL } else { WIDE };
                (along > 0.0 && along < most && aside < wide).then_some((along, *who))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let far = hit.map_or(most, |(along, _)| along);
        let right = unit(cross(ahead, [0.0, 1.0, 0.0]));
        let up = cross(right, ahead);
        let from = [0, 1, 2].map(|i| {
            eye[i] + ahead[i] * MUZZLE[0].min(far) + right[i] * MUZZLE[1] + up[i] * MUZZLE[2]
        });
        self.flying.push(Dart {
            from,
            to: [0, 1, 2].map(|i| eye[i] + ahead[i] * far),
            age: 0.0,
            long: far / SPEED,
            who: hit.map(|(_, who)| who),
            sticks: hit.is_none() && end.is_some(),
        });
    }

    /// Goes on by `dt`. Says who was hit meanwhile.
    pub fn step(&mut self, dt: f32) -> Vec<Who> {
        for dart in &mut self.flying {
            dart.age += dt;
        }
        let there = |dart: &Dart| dart.age >= dart.long;
        let landed: Vec<Dart> = self.flying.iter().copied().filter(there).collect();
        self.flying.retain(|dart| !there(dart));
        self.stuck.extend(landed.iter().filter(|dart| dart.sticks));
        let over = self.stuck.len().saturating_sub(STUCK);
        self.stuck.drain(..over);
        landed.iter().filter_map(|dart| dart.who).collect()
    }

    pub fn fly(&self) -> bool {
        !self.flying.is_empty()
    }

    /// Takes down what sticks: the walls have changed.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// `still` leaves out those on their way.
    pub fn draw(&self, out: &mut Blocks, still: bool) {
        let flying = self.flying.iter().filter(|_| !still);
        for dart in flying.chain(&self.stuck) {
            let part = (dart.age / dart.long.max(0.001)).min(1.0);
            let way = [0, 1, 2].map(|i| dart.to[i] - dart.from[i]);
            let back = unit(way.map(|v| -v));
            let right = unit(cross([0.0, 1.0, 0.0], back));
            let at = [0, 1, 2].map(|i| dart.from[i] + way[i] * part);
            let place = Place::facing(at, right, cross(back, right), back);
            let far = dart.long * SPEED * part;
            let grown = (far / PLAIN).clamp(1.0, LARGEST);
            for (size, color) in DART {
                out.part(&place, size.map(|v| v * grown), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::building::Plan;
    use super::*;

    #[test]
    fn a_dart_hits_who_is_under_the_dot_and_no_wall_before_them() {
        let camera = Camera::new(&Plan::new(1));
        let (eye, ahead) = camera.aim();
        let at = |far: f32| [0, 1, 2].map(|i| eye[i] + ahead[i] * far);
        let who = Who::lead(7);
        let people = [(who, at(60.0))];
        let mut darts = Darts::default();
        darts.fire(&camera, &[], &people);
        assert_eq!((darts.step(0.01), darts.fly()), (vec![], true));
        assert_eq!((darts.step(1.0), darts.fly()), (vec![who], false));
        assert!(darts.stuck.is_empty());
        // A wall between them takes the dart, and keeps it.
        let [x, y, z] = at(30.0);
        let mut wall = Blocks::default();
        wall.solid(
            &Place::HERE,
            [x - 2.0, y - 9.0, z - 9.0, 4.0, 18.0, 18.0],
            0,
        );
        darts.fire(&camera, &[&wall], &people);
        assert_eq!((darts.step(1.0), darts.stuck.len()), (vec![], 1));
        // Beside the dot nobody is hit.
        let beside = at(60.0);
        let beside = [(who, [beside[0], beside[1] + 30.0, beside[2]])];
        darts.fire(&camera, &[], &beside);
        assert!(darts.step(1.0).is_empty());
    }
}
