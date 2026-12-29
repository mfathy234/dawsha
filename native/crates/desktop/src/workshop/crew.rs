//! Where each worker is and what it does there, worked out from what its session does.

use super::building::{Plan, CORRIDOR};
use super::facts::{Room, Who};
use super::math::{turn, V3};
use super::people::{Doing, Pose};
use crate::frame::model::State;
use std::collections::HashMap;

/// Units a worker walks in a second.
const PACE: f32 = 34.0;
/// The most that stand at the tea cart; the rest rest at their desks.
const AT_TEA: usize = 6;
const TEA: [(f32, f32); AT_TEA] = [
    (-12.0, 77.0),
    (36.0, 78.0),
    (-27.0, 70.0),
    (50.0, 69.0),
    (-41.0, 78.0),
    (64.0, 78.0),
];
/// How long a finished worker hops and its confetti flies, and how long a box flies to the shelf.
pub const PARTY: f32 = 2.4;
pub const FLIGHT: f32 = 0.8;
/// Where helpers sit: along from the desk of who they work for, and before it.
pub const HELPERS: [f32; 3] = [0.0, -17.0, 17.0];
pub const BEFORE_DESK: f32 = 36.0;
/// How long a worker is dizzy after a hit.
pub const DIZZY: f32 = 1.5;
const CRIES: [&str; 5] = [
    "Ouch!",
    "Hey!",
    "I'm on it!",
    "Not the head!",
    "Faster, OK!",
];

/// One worker of the building.
#[derive(Debug, Clone)]
pub struct Man {
    pub room: usize,
    pub desk: usize,
    pub x: f32,
    pub z: f32,
    pub heading: f32,
    path: Vec<(f32, f32)>,
    at_tea: Option<usize>,
    pub seated: bool,
    state: State,
    done: usize,
    /// Seconds since it finished, and since its last step was done.
    pub party: Option<f32>,
    pub flight: Option<f32>,
}

impl Man {
    pub fn walks(&self) -> bool {
        !self.path.is_empty()
    }

    /// Its own rhythm, so no two move alike.
    pub fn beat(&self) -> f32 {
        self.room as f32 * 1.7 + self.desk as f32 * 0.9
    }

    fn step(&mut self, dt: f32) {
        let mut left = PACE * dt;
        while let Some((x, z)) = self.path.first().copied() {
            let (dx, dz) = (x - self.x, z - self.z);
            let far = dx.hypot(dz);
            if far > left {
                self.x += dx / far * left;
                self.z += dz / far * left;
                self.heading = turn(self.heading, dx.atan2(dz), (dt * 11.0).min(1.0));
                return;
            }
            (self.x, self.z) = (x, z);
            left -= far;
            self.path.remove(0);
        }
        self.heading = turn(self.heading, 0.0, (dt * 9.0).min(1.0));
    }

    fn count(&mut self, dt: f32) {
        let on = |time: Option<f32>, long: f32| time.map(|t| t + dt).filter(|t| *t < long);
        self.party = on(self.party, PARTY);
        self.flight = on(self.flight, FLIGHT);
    }
}

/// Everybody, by session.
#[derive(Debug, Default)]
pub struct Crew {
    pub men: HashMap<u64, Man>,
    /// Seconds since the last hit of each that got one, and how many it got.
    hits: HashMap<Who, (f32, usize)>,
    opened: bool,
}

impl Crew {
    /// Follows the sessions: who came, who left, and where each should be. `still` puts them there at once.
    pub fn follow(&mut self, rooms: &[Room], plan: &Plan, still: bool) {
        let mut resting = 0;
        let mut open = Vec::new();
        for (room, held) in rooms.iter().enumerate() {
            for (desk, worker) in held.desks.iter().enumerate() {
                open.push(worker.id);
                let rests = worker.state == State::Idle && !worker.limited;
                let tea = (rests && resting < AT_TEA).then_some(resting);
                resting += usize::from(rests);
                let Some(way) = plan.way_in(room, desk) else {
                    continue;
                };
                let seat = way[2];
                let place = |tea: Option<usize>| {
                    tea.map_or(seat, |at| {
                        let x = (plan.cart + TEA[at].0).clamp(8.0, plan.width - 8.0);
                        (x, TEA[at].1)
                    })
                };
                let new = Man {
                    room,
                    desk,
                    x: place(tea).0,
                    z: place(tea).1,
                    heading: 0.0,
                    path: Vec::new(),
                    at_tea: tea,
                    seated: tea.is_none(),
                    state: worker.state,
                    done: worker.done,
                    party: None,
                    flight: None,
                };
                // Whoever is here when the page opens is in place; a later one comes in by the door.
                let late = self.opened && !still && !self.men.contains_key(&worker.id);
                let man = self.men.entry(worker.id).or_insert(new);
                if late {
                    (man.x, man.z) = (plan.width - 6.0, CORRIDOR);
                    man.seated = false;
                    man.path = to(man, tea, place(tea), way);
                }
                if (man.room, man.desk, man.at_tea) != (room, desk, tea) {
                    // The way out of the old place comes first, unless the building itself changed.
                    let known = plan.way_in(man.room, man.desk).filter(|w| {
                        man.seated && (w[2].0 - man.x).abs() + (w[2].1 - man.z).abs() < 1.0
                    });
                    let mut path: Vec<_> = known.map_or(Vec::new(), |w| vec![w[1], w[0]]);
                    path.extend(to(man, tea, place(tea), way));
                    (man.room, man.desk, man.at_tea) = (room, desk, tea);
                    man.path = path;
                }
                if worker.state == State::Done && man.state != State::Done && !still {
                    man.party = Some(0.0);
                }
                if worker.done > man.done && worker.total > 0 && !still {
                    man.flight = Some(0.0);
                }
                (man.state, man.done) = (worker.state, worker.done);
                if still {
                    if let Some(end) = man.path.last().copied() {
                        (man.x, man.z) = end;
                        man.path.clear();
                    }
                }
                man.seated = man.at_tea.is_none() && man.path.is_empty();
            }
        }
        self.men.retain(|id, _| open.contains(id));
        self.hits.retain(|who, _| open.contains(&who.session));
        self.opened = true;
    }

    pub fn step(&mut self, dt: f32) {
        for man in self.men.values_mut() {
            man.step(dt);
            man.count(dt);
            man.seated = man.at_tea.is_none() && man.path.is_empty();
        }
    }

    /// Lets the dizzy ones come round, also where nothing else moves.
    pub fn recover(&mut self, dt: f32) {
        for (age, _) in self.hits.values_mut() {
            *age = (*age + dt).min(DIZZY);
        }
    }

    pub fn dizzy(&self) -> bool {
        self.hits.values().any(|(age, _)| *age < DIZZY)
    }

    pub fn take_hit(&mut self, who: Who) {
        let (age, many) = self.hits.entry(who).or_insert((0.0, 0));
        (*age, *many) = (0.0, *many + 1);
    }

    /// Seconds since a hit it is still dizzy from.
    pub fn hit(&self, who: Who) -> Option<f32> {
        self.hits
            .get(&who)
            .map(|(age, _)| *age)
            .filter(|age| *age < DIZZY)
    }

    /// What it says while it is dizzy.
    pub fn cry(&self, who: Who) -> Option<&'static str> {
        self.hit(who)?;
        let (_, many) = self.hits.get(&who)?;
        let own = who.helper.unwrap_or(who.session) % CRIES.len() as u64;
        Some(CRIES[(many + own as usize) % CRIES.len()])
    }

    /// Everybody with their place: the workers, and the helpers before their desks.
    pub fn everybody(&self, rooms: &[Room], plan: &Plan) -> Vec<(Who, V3)> {
        let mut all = Vec::new();
        for (room, held) in rooms.iter().enumerate() {
            for (desk, worker) in held.desks.iter().enumerate() {
                if let Some(man) = self.men.get(&worker.id) {
                    let up = if man.seated { 16.0 } else { 7.0 };
                    all.push((Who::lead(worker.id), [man.x, up, man.z]));
                }
                let Some(at) = plan.desk(room, desk) else {
                    continue;
                };
                for (helper, along) in worker.helpers.iter().zip(HELPERS) {
                    let who = Who {
                        session: worker.id,
                        helper: Some(helper.key),
                    };
                    all.push((who, [at.0 + along, 5.0, at.1 + BEFORE_DESK]));
                }
            }
        }
        all
    }

    /// Whether somebody walks, hops or sends a box to the shelf.
    pub fn moves(&self) -> bool {
        self.men
            .values()
            .any(|man| man.walks() || man.party.is_some() || man.flight.is_some())
    }
}

/// Along the corridor to a place in it, or on to a desk.
fn to(man: &Man, tea: Option<usize>, end: (f32, f32), way: [(f32, f32); 3]) -> Vec<(f32, f32)> {
    match tea {
        Some(_) => vec![(end.0, CORRIDOR), end],
        None => [vec![(man.x, CORRIDOR)], way.to_vec()].concat(),
    }
}

/// How a worker holds itself.
pub fn pose(man: &Man, worker: &super::Worker, time: f32) -> Pose {
    let doing = match worker.state {
        _ if !man.seated => Doing::Stands,
        _ if worker.limited => Doing::Sleeps,
        State::Working => Doing::Types,
        State::Needs => Doing::Asks,
        _ => Doing::Stands,
    };
    let time = time + man.beat();
    Pose {
        doing,
        walks: man.walks(),
        cup: man.at_tea.is_some() && !man.walks(),
        blinks: time % 3.7 < 0.13,
        time,
    }
}
