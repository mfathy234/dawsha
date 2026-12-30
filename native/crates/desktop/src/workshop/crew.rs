//! Where each worker is and what it does there, worked out from what its session does.

use super::building::{Plan, CORRIDOR, LOWER, SEAT};
use super::facts::{Room, Who, Worker};
use super::math::{turn, V3};
use super::people::{Doing, Pose};
use crate::frame::model::State;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::time::{Duration, Instant};

/// How long a walk takes, whatever the way, and the slowest and fastest a worker goes for it.
const TRIP: f32 = 1.5;
const PACE: (f32, f32) = (46.0, 200.0);
/// How long a worker stays at the table after its last helper: the next one often comes at once.
const LINGERS: Duration = Duration::from_secs(5);
/// How long somebody rests at the desk before going for tea.
const RESTS: Duration = Duration::from_secs(120);
/// The most that stand at the tea cart; the rest rest at their desks.
const AT_TEA: usize = 6;
/// Along the windows, so the way through the corridor stays free.
const TEA: [(f32, f32); AT_TEA] = [
    (-10.0, 79.0),
    (34.0, 79.0),
    (-26.0, 80.0),
    (50.0, 80.0),
    (-42.0, 79.0),
    (66.0, 79.0),
];
/// How long a finished worker hops and its confetti flies, and how long a box flies to the shelf.
pub const PARTY: f32 = 2.4;
pub const FLIGHT: f32 = 0.8;
/// How many helpers of one worker are shown.
const HELPERS: usize = 3;
/// The table a worker and its helpers stand round: how far before the desk, and how far they stand from its middle.
pub const TABLE: f32 = 40.0;
const ROUND: f32 = 12.5;
/// How long a note is written, and when it hangs under the shelf.
pub const WRITES: f32 = 1.0;
pub const NOTE: f32 = 2.2;
/// How long a worker is dizzy after a hit.
pub const DIZZY: f32 = 1.5;
const CRIES: [&str; 5] = [
    "Ouch!",
    "Hey!",
    "I'm on it!",
    "Not the head!",
    "Faster, OK!",
];

/// Where a worker is when it does not walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stay {
    Desk,
    Tea(usize),
    /// With its helpers, round their table.
    Table,
}

/// One worker of the building.
#[derive(Debug, Clone)]
pub struct Man {
    pub room: usize,
    pub desk: usize,
    pub x: f32,
    pub z: f32,
    pub heading: f32,
    path: Vec<(f32, f32)>,
    pace: f32,
    stay: Stay,
    /// When it last had a helper.
    helped: Option<Instant>,
    /// Since when it has nothing to do; None while it has.
    idle: Option<Instant>,
    pub seated: bool,
    state: State,
    done: usize,
    /// Seconds since it finished, and since its last step was done.
    pub party: Option<f32>,
    pub flight: Option<f32>,
    notes: usize,
    /// Seconds since it began to write its last note.
    pub note: Option<f32>,
}

impl Man {
    pub fn walks(&self) -> bool {
        !self.path.is_empty()
    }

    /// Its own rhythm, so no two move alike.
    pub fn beat(&self) -> f32 {
        self.room as f32 * 1.7 + self.desk as f32 * 0.9
    }

    fn sits(&self) -> bool {
        self.stay == Stay::Desk && self.path.is_empty()
    }

    pub fn huddles(&self) -> bool {
        self.stay == Stay::Table && self.path.is_empty()
    }

    /// Sets off along `path`, faster when it is far.
    fn go(&mut self, path: Vec<(f32, f32)>) {
        let mut from = (self.x, self.z);
        let mut long = 0.0;
        for to in &path {
            long += (to.0 - from.0).hypot(to.1 - from.1);
            from = *to;
        }
        self.pace = (long / TRIP).clamp(PACE.0, PACE.1);
        self.path = path;
    }

    /// Where it looks when it stands: those with a cup half to each other.
    fn front(&self) -> f32 {
        match self.stay {
            Stay::Tea(at) if at % 2 == 0 => 0.75,
            Stay::Tea(_) => -0.75,
            _ => 0.0,
        }
    }

    fn step(&mut self, dt: f32) {
        let mut left = self.pace * dt;
        while let Some((x, z)) = self.path.first().copied() {
            let (dx, dz) = (x - self.x, z - self.z);
            let far = dx.hypot(dz);
            if far > left {
                self.x += dx / far * left;
                self.z += dz / far * left;
                self.heading = turn(self.heading, dx.atan2(dz), (dt * 14.0).min(1.0));
                return;
            }
            (self.x, self.z) = (x, z);
            left -= far;
            self.path.remove(0);
        }
        self.heading = turn(self.heading, self.front(), (dt * 9.0).min(1.0));
    }

    fn new(worker: &Worker, (room, desk): (usize, usize), stay: Stay, at: (f32, f32)) -> Self {
        let mut man = Self {
            room,
            desk,
            x: at.0,
            z: at.1,
            heading: 0.0,
            path: Vec::new(),
            pace: PACE.0,
            stay,
            helped: None,
            idle: None,
            seated: stay == Stay::Desk,
            state: worker.state,
            done: worker.done,
            party: None,
            flight: None,
            notes: worker.notes,
            note: None,
        };
        man.heading = man.front();
        man
    }

    /// Takes over what its session did since the last look, and starts what shows it.
    fn notice(&mut self, worker: &Worker, still: bool, now: Instant) {
        if worker.state == State::Done && self.state != State::Done && !still {
            self.party = Some(0.0);
        }
        if worker.done > self.done && worker.total > 0 && !still {
            self.flight = Some(0.0);
        }
        if worker.notes > self.notes && !still && !self.walks() {
            self.note = Some(0.0);
        }
        if !worker.helpers.is_empty() {
            self.helped = Some(now);
        }
        let rests = worker.state == State::Idle && !worker.kept;
        self.idle = rests.then(|| self.idle.unwrap_or(now));
        (self.state, self.done, self.notes) = (worker.state, worker.done, worker.notes);
    }

    fn count(&mut self, dt: f32) {
        let on = |time: Option<f32>, long: f32| time.map(|t| t + dt).filter(|t| *t < long);
        self.party = on(self.party, PARTY);
        self.flight = on(self.flight, FLIGHT);
        self.note = on(self.note, NOTE);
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
    /// The place at the cart it keeps, or the first free one. None when it stays at the desk.
    fn tea(&self, worker: &Worker, now: Instant) -> Option<usize> {
        let rests = worker.state == State::Idle && !worker.limited && !worker.kept;
        let man = self.men.get(&worker.id);
        let long = match man.map(|man| man.idle) {
            Some(Some(since)) => now.saturating_duration_since(since) >= RESTS,
            Some(None) => false,
            // Nobody saw it work since the page opened.
            None => !self.opened,
        };
        let held = man.and_then(|man| match man.stay {
            Stay::Tea(at) => Some(at),
            _ => None,
        });
        if !rests || !(long || held.is_some()) {
            return None;
        }
        let taken = |at: &usize| {
            let there = |(id, man): (&u64, &Man)| *id != worker.id && man.stay == Stay::Tea(*at);
            self.men.iter().any(there)
        };
        held.or_else(|| (0..AT_TEA).find(|at| !taken(at)))
    }

    /// Whether it belongs at the table with its helpers.
    fn huddles(&self, worker: &Worker, now: Instant) -> bool {
        let man = self.men.get(&worker.id);
        let just = man.and_then(|man| man.helped).is_some_and(|at| {
            now.saturating_duration_since(at) < LINGERS && worker.state == State::Working
        });
        !worker.limited && (just || !worker.helpers.is_empty())
    }

    /// Follows the sessions: who came, who left, and where each should be. `still` puts them there at once.
    pub fn follow(&mut self, rooms: &[Room], plan: &Plan, still: bool, now: Instant) {
        let mut open = Vec::new();
        for (room, held) in rooms.iter().enumerate() {
            for (desk, worker) in held.desks.iter().enumerate() {
                open.push(worker.id);
                let Some(way) = plan.way_in(room, desk) else {
                    continue;
                };
                let stay = match self.tea(worker, now) {
                    _ if self.huddles(worker, now) => Stay::Table,
                    Some(at) => Stay::Tea(at),
                    None => Stay::Desk,
                };
                let end = place(plan, way, stay);
                // Whoever is here when the page opens is in place; a later one comes in by the door.
                let late = self.opened && !still && !self.men.contains_key(&worker.id);
                let new = || Man::new(worker, (room, desk), stay, end);
                let man = self.men.entry(worker.id).or_insert_with(new);
                if late {
                    (man.x, man.z) = (plan.width - 6.0, CORRIDOR);
                    man.go(route(plan, man, stay, end, way));
                } else if (man.room, man.desk) != (room, desk) {
                    // The list was sorted anew: nobody wanders about for that.
                    (man.x, man.z) = end;
                    man.path.clear();
                } else if man.stay != stay {
                    man.go(route(plan, man, stay, end, way));
                } else if man.path.is_empty() {
                    // The building may have grown around it.
                    (man.x, man.z) = end;
                }
                (man.room, man.desk, man.stay) = (room, desk, stay);
                man.notice(worker, still, now);
                if still {
                    (man.x, man.z) = end;
                    man.path.clear();
                    man.heading = man.front();
                }
                man.seated = man.sits();
            }
        }
        self.men.retain(|id, _| open.contains(id));
        self.hits.retain(|who, _| open.contains(&who.session));
        self.opened = true;
    }

    /// The building was made anew: whoever was on the way is there.
    pub fn rebuilt(&mut self) {
        for man in self.men.values_mut() {
            man.path.clear();
        }
    }

    pub fn step(&mut self, dt: f32) {
        for man in self.men.values_mut() {
            man.step(dt);
            man.count(dt);
            man.seated = man.sits();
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
                let Some(desk) = plan.desk(room, desk) else {
                    continue;
                };
                for (helper, (x, z, _)) in worker.helpers.iter().zip(round(worker, desk)) {
                    let who = Who {
                        session: worker.id,
                        helper: Some(helper.key),
                    };
                    all.push((who, [x, 5.0, z]));
                }
            }
        }
        all
    }

    /// Whether somebody walks, hops or sends a box to the shelf.
    pub fn moves(&self) -> bool {
        self.men.values().any(|man| {
            man.walks() || man.party.is_some() || man.flight.is_some() || man.note.is_some()
        })
    }
}

/// Where a worker stands or sits for `stay`.
fn place(plan: &Plan, way: [(f32, f32); 3], stay: Stay) -> (f32, f32) {
    let (x, seat) = way[2];
    match stay {
        Stay::Desk => (x, seat),
        Stay::Table => (x, seat - SEAT + TABLE - ROUND),
        Stay::Tea(at) => {
            let x = (plan.cart + TEA[at].0).clamp(8.0, plan.width - 8.0);
            (x, TEA[at].1)
        }
    }
}

/// From where it is to `end`: out by the aisle of the room, along the corridor, and in by the aisle.
fn route(
    plan: &Plan,
    man: &Man,
    stay: Stay,
    end: (f32, f32),
    way: [(f32, f32); 3],
) -> Vec<(f32, f32)> {
    let hall = (LOWER - 24.0..LOWER).contains(&man.z);
    let mut path = Vec::new();
    if hall {
        path.push((man.x, CORRIDOR));
    } else if let Some(out) = plan.way_in(man.room, man.desk) {
        path.push((out[0].0, man.z));
        if matches!(stay, Stay::Tea(_)) {
            path.push(out[0]);
        }
    }
    match stay {
        Stay::Tea(_) => path.push((end.0, CORRIDOR)),
        _ if hall => path.extend([way[0], (way[0].0, end.1)]),
        _ => path.push((way[0].0, end.1)),
    }
    path.push(end);
    path
}

/// Where the helpers of a worker stand round the table before its desk, and where each looks: at its middle. The
/// worker itself has the side of the desk.
pub fn round(worker: &Worker, (x, z): (f32, f32)) -> impl Iterator<Item = (f32, f32, f32)> {
    // Each keeps its side when another one comes.
    const SIDES: [f32; HELPERS] = [1.15, -1.15, 0.0];
    let sides = SIDES.into_iter().take(worker.helpers.len());
    sides.map(move |side| {
        let (s, c) = side.sin_cos();
        (x + s * ROUND, z + TABLE + c * ROUND, side + PI)
    })
}

/// How a worker holds itself.
pub fn pose(man: &Man, worker: &super::Worker, time: f32) -> Pose {
    let doing = match worker.state {
        _ if man.walks() => Doing::Stands,
        _ if man.huddles() => match worker.state {
            State::Needs => Doing::Asks,
            _ => Doing::Talks,
        },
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
        cup: matches!(man.stay, Stay::Tea(_)) && !man.walks(),
        blinks: time % 3.7 < 0.13,
        time,
    }
}
