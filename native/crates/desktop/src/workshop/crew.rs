//! Where each worker is and what it does there, worked out from what its session does.

use super::building::{Plan, CORRIDOR, LOWER, SEAT};
use super::facts::{Room, Who, Worker};
use super::math::V3;
use super::office::DOOR;
use super::people::{Doing, Pose};
use super::review::{self, Review};
use super::walker::{Trip, Walker};
use crate::frame::model::State;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::time::{Duration, Instant};

/// A walk about the rooms, and one to the person's office or back.
const TRIP: Trip = Trip {
    time: 1.5,
    pace: (46.0, 200.0),
};
const CALLED: Trip = Trip {
    time: 3.1,
    pace: (78.0, 330.0),
};
/// How long after each other they set off when all are called, and when all go back.
const COMES: f32 = 0.16;
const LEAVES: f32 = 0.14;
/// How much later their helpers do, and one helper after the other.
const HELPER: (f32, f32) = (0.3, 0.14);
/// How high somebody sits at a desk.
const STOOL: f32 = 9.2;
/// People walk as people do: at this share of the pace of the little figures, and never faster than a run.
const PEOPLE: (f32, f32) = (0.45, 44.0);
/// How high the middle of a person is, standing and seated: where a dart or a click finds them.
const CHEST: (f32, f32) = (14.5, 12.5);
/// How long a worker stays at the table after its last helper: the next one often comes at once.
const LINGERS: Duration = Duration::from_secs(5);
/// How long somebody with nothing to do stays at the desk before going for tea: as long as the confetti flies.
const RESTS: Duration = Duration::from_secs(4);
/// The most that stand at the tea cart; the rest drink theirs at their desks.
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
    /// In the person's office: which place of how many.
    Office(usize, usize),
    /// On the step there: it is its turn.
    Step,
}

impl Stay {
    fn called(self) -> bool {
        matches!(self, Self::Office(..) | Self::Step)
    }
}

/// One worker of the building.
#[derive(Debug, Clone)]
pub struct Man {
    pub room: usize,
    pub desk: usize,
    pub walk: Walker,
    stay: Stay,
    /// Its place at the tea cart, kept while it is in the office.
    tea: Option<usize>,
    /// Whether it carries its laptop: it goes on with its work in the office and on the way back.
    pub carries: bool,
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
        self.walk.walks()
    }

    /// Whether it is in the person's office, or on the way there.
    pub fn called(&self) -> bool {
        self.stay.called()
    }

    /// How high its feet are.
    pub fn up(&self) -> f32 {
        if self.seated {
            STOOL
        } else {
            review::floor(self.walk.x, self.walk.z)
        }
    }

    /// Its own rhythm, so no two move alike.
    pub fn beat(&self) -> f32 {
        self.room as f32 * 1.7 + self.desk as f32 * 0.9
    }

    fn sits(&self) -> bool {
        if self.walk.waits() {
            return self.seated;
        }
        self.stay == Stay::Desk && !self.walks()
    }

    pub fn huddles(&self) -> bool {
        self.stay == Stay::Table && !self.walks()
    }

    /// Where it looks when it stands: those with a cup half to each other.
    fn front(&self) -> f32 {
        match self.stay {
            Stay::Tea(at) if at % 2 == 0 => 0.75,
            Stay::Tea(_) => -0.75,
            Stay::Office(..) | Stay::Step => -FRAC_PI_2,
            _ => 0.0,
        }
    }

    fn new(worker: &Worker, (room, desk): (usize, usize), stay: Stay, at: (f32, f32)) -> Self {
        let mut man = Self {
            room,
            desk,
            walk: Walker::at(at, 0.0),
            stay,
            tea: None,
            carries: false,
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
        man.walk.heading = man.front();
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
        let rests = worker.rests() && !worker.kept;
        self.idle = rests.then(|| self.idle.unwrap_or(now));
        (self.state, self.done, self.notes) = (worker.state, worker.done, worker.notes);
        self.carries = if self.called() {
            self.carries || (worker.state == State::Working && !worker.limited)
        } else {
            self.carries && self.walks() && !still
        };
        self.tea = match self.stay {
            Stay::Tea(at) => Some(at),
            Stay::Office(..) | Stay::Step => self.tea,
            Stay::Desk | Stay::Table => None,
        };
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
    /// The helpers that left their table for the office, until they are back at it.
    aides: HashMap<Who, Aide>,
    /// Who is called into the office, and whose turn it is.
    pub review: Option<Review>,
    /// Whether they are people, as tall as the person who walks in.
    pub tall: bool,
    opened: bool,
}

/// A helper on the way to the office, in it or on the way back.
#[derive(Debug)]
struct Aide {
    walk: Walker,
    /// Its place in the office; None on the way back.
    goal: Option<(f32, f32)>,
}

/// Where a helper is, where it looks, and whether its legs move.
#[derive(Debug, Clone, Copy)]
pub struct Stand {
    pub x: f32,
    pub z: f32,
    pub looks: f32,
    pub walks: bool,
}

impl Crew {
    /// Nobody yet. `tall` when they are people.
    pub fn of(tall: bool) -> Self {
        Self {
            tall,
            ..Self::default()
        }
    }

    /// The place at the cart it keeps, or the first free one. None when it stays at the desk.
    fn tea(&self, worker: &Worker, now: Instant) -> Option<usize> {
        let rests = worker.rests() && !worker.limited && !worker.kept;
        let man = self.men.get(&worker.id);
        let long = match man.map(|man| man.idle) {
            Some(Some(since)) => now.saturating_duration_since(since) >= RESTS,
            Some(None) => false,
            // Nobody saw it work since the page opened.
            None => !self.opened,
        };
        let held = man.and_then(|man| man.tea);
        if !rests || !(long || held.is_some()) {
            return None;
        }
        let taken = |at: &usize| {
            let there = |(id, man): (&u64, &Man)| *id != worker.id && man.tea == Some(*at);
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

    /// Its place in the office, if it is called there.
    fn call(&self, worker: u64) -> Option<Stay> {
        let review = self.review.as_ref()?;
        let at = review.order.iter().position(|id| *id == worker)?;
        if review.turn == Some(at) {
            Some(Stay::Step)
        } else {
            Some(Stay::Office(at, review.order.len()))
        }
    }

    /// Whether everybody who was called stands in their place.
    pub fn gathered(&self) -> bool {
        self.review.is_some()
            && !self.men.values().any(|man| man.called() && man.walks())
            && !self.aides.values().any(|aide| aide.walk.walks())
    }

    /// Sends the helpers of a worker after it to the office, and back to their table.
    fn escort(&mut self, worker: &Worker, way: [(f32, f32); 3], still: bool) {
        let place = self.review.as_ref().and_then(|review| {
            let at = review.order.iter().position(|id| *id == worker.id)?;
            Some((at, review::place(at, review.order.len())))
        });
        let desk = (way[2].0, way[2].1 - SEAT);
        for (i, (helper, (x, z, looks))) in
            worker.helpers.iter().zip(round(worker, desk)).enumerate()
        {
            let who = Who {
                session: worker.id,
                helper: Some(helper.key),
            };
            let goal = place.map(|(_, lead)| review::behind(lead, i));
            if goal.is_none() && !self.aides.contains_key(&who) {
                continue;
            }
            let aide = self.aides.entry(who).or_insert_with(|| Aide {
                walk: Walker::at((x, z), looks),
                goal: None,
            });
            if aide.goal != goal {
                let turn = place.map_or(0, |(at, _)| at);
                let wait = COMES * turn as f32 + HELPER.0 + HELPER.1 * i as f32;
                let path = match goal {
                    Some(end) => to_office(Some(way), aide.walk.place(), end),
                    None => route(Some(way), aide.walk.place(), Stay::Table, (x, z), way),
                };
                aide.walk.go(path, CALLED, wait);
                aide.goal = goal;
            }
            if still {
                aide.walk.put(goal.unwrap_or((x, z)));
                aide.walk.heading = -FRAC_PI_2;
            }
        }
    }

    /// Where the helpers of a worker are: round the table before its desk, or wherever they went with it.
    pub fn helpers(&self, worker: &Worker, desk: (f32, f32)) -> Vec<(Who, Stand)> {
        let stands = round(worker, desk).zip(&worker.helpers);
        let stand = |((x, z, looks), helper): ((f32, f32, f32), &super::Helper)| {
            let who = Who {
                session: worker.id,
                helper: Some(helper.key),
            };
            let away = self.aides.get(&who).map(|aide| Stand {
                x: aide.walk.x,
                z: aide.walk.z,
                looks: aide.walk.heading,
                walks: aide.walk.strides(),
            });
            let here = Stand {
                x,
                z,
                looks,
                walks: false,
            };
            (who, away.unwrap_or(here))
        };
        stands.map(stand).collect()
    }

    /// Puts one worker where it belongs, or on the way there.
    fn lead(
        &mut self,
        worker: &Worker,
        (room, desk): (usize, usize),
        (plan, way): (&Plan, [(f32, f32); 3]),
        still: bool,
        now: Instant,
    ) {
        let tea = self.tea(worker, now);
        let stay = match self.call(worker.id) {
            Some(stay) => stay,
            None if self.huddles(worker, now) => Stay::Table,
            None => tea.map_or(Stay::Desk, Stay::Tea),
        };
        let end = place(plan, way, stay);
        // Whoever is here when the page opens is in place; a later one comes in by the door.
        let late = self.opened && !still && !self.men.contains_key(&worker.id);
        let new = || Man::new(worker, (room, desk), stay, end);
        let man = self.men.entry(worker.id).or_insert_with(new);
        let out = plan.way_in(man.room, man.desk);
        let moved = (man.room, man.desk) != (room, desk);
        if late {
            man.walk.put((plan.width - 6.0, CORRIDOR));
            let path = route(out, man.walk.place(), stay, end, way);
            man.walk.go(path, TRIP, 0.0);
        } else if moved && !(man.called() || stay.called()) {
            // The list was sorted anew: nobody wanders about for that.
            man.walk.put(end);
        } else if man.stay != stay {
            let path = route(out, man.walk.place(), stay, end, way);
            let (trip, wait) = match (man.stay, stay) {
                (from, Stay::Office(at, _)) if !from.called() => (CALLED, COMES * at as f32),
                (Stay::Office(at, _), to) if !to.called() => (CALLED, LEAVES * at as f32),
                (Stay::Step, to) if !to.called() => (CALLED, 0.0),
                _ => (TRIP, 0.0),
            };
            man.walk.go(path, trip, wait);
        } else if !man.walks() {
            // The building may have grown around it.
            man.walk.put(end);
        }
        (man.room, man.desk, man.stay) = (room, desk, stay);
        if still {
            man.walk.put(end);
            man.walk.heading = man.front();
        }
        man.notice(worker, still, now);
        man.seated = man.sits();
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
                self.lead(worker, (room, desk), (plan, way), still, now);
                self.escort(worker, way, still);
            }
        }
        self.men.retain(|id, _| open.contains(id));
        self.hits.retain(|who, _| open.contains(&who.session));
        // Whoever is back at the table stands there again, and one that ended is gone.
        let working = |who: &Who| {
            let mut all = rooms.iter().flat_map(|room| &room.desks);
            all.any(|w| w.id == who.session && w.helpers.iter().any(|h| Some(h.key) == who.helper))
        };
        self.aides
            .retain(|who, aide| working(who) && (aide.goal.is_some() || aide.walk.walks()));
        self.opened = true;
    }

    /// The building was made anew: whoever was on the way is there.
    pub fn rebuilt(&mut self) {
        for man in self.men.values_mut() {
            man.walk.stop();
        }
        self.aides.clear();
    }

    pub fn step(&mut self, dt: f32) {
        let tall = self.tall;
        let pace = |walk: &Walker| {
            if tall {
                walk.slowed(dt, PEOPLE.0, PEOPLE.1)
            } else {
                dt
            }
        };
        for man in self.men.values_mut() {
            let (front, passed) = (man.front(), pace(&man.walk));
            man.walk.step(passed, front);
            man.count(dt);
            man.seated = man.sits();
        }
        for aide in self.aides.values_mut() {
            let passed = pace(&aide.walk);
            aide.walk.step(passed, -FRAC_PI_2);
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
                    let up = match (self.tall, man.seated) {
                        (true, true) => CHEST.1,
                        (true, false) => man.up() + CHEST.0,
                        (false, _) => man.up() + 7.0,
                    };
                    all.push((Who::lead(worker.id), [man.walk.x, up, man.walk.z]));
                }
                let Some(desk) = plan.desk(room, desk) else {
                    continue;
                };
                let helpers = self.helpers(worker, desk).into_iter();
                let up = if self.tall { CHEST.0 } else { 5.0 };
                all.extend(helpers.map(|(who, at)| (who, [at.x, up, at.z])));
            }
        }
        all
    }

    /// Whether somebody walks, hops or sends a box to the shelf.
    pub fn moves(&self) -> bool {
        self.men.values().any(|man| {
            man.walks() || man.party.is_some() || man.flight.is_some() || man.note.is_some()
        }) || self.aides.values().any(|aide| aide.walk.walks())
    }
}

/// Where a worker stands or sits for `stay`.
fn place(plan: &Plan, way: [(f32, f32); 3], stay: Stay) -> (f32, f32) {
    let (x, seat) = way[2];
    match stay {
        Stay::Desk => (x, seat),
        Stay::Table => (x, seat - SEAT + TABLE - ROUND),
        Stay::Office(at, count) => review::place(at, count),
        Stay::Step => review::STEP,
        Stay::Tea(at) => {
            let x = (plan.cart + TEA[at].0).clamp(8.0, plan.width - 8.0);
            (x, TEA[at].1)
        }
    }
}

/// From where somebody is to `end`: out by the aisle of the room, along the corridor, and in by the aisle. `out` is the
/// way into the room they are in.
fn route(
    out: Option<[(f32, f32); 3]>,
    (x, z): (f32, f32),
    stay: Stay,
    end: (f32, f32),
    way: [(f32, f32); 3],
) -> Vec<(f32, f32)> {
    if stay.called() {
        return to_office(out, (x, z), end);
    }
    let office = x < DOOR.0;
    let hall = office || (LOWER - 24.0..LOWER).contains(&z);
    let mut path = Vec::new();
    if office {
        path.push(DOOR);
    } else if hall {
        path.push((x, CORRIDOR));
    } else if let Some(out) = out {
        path.push((out[0].0, z));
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

/// The same into the person's office, or from one place in it to another.
fn to_office(out: Option<[(f32, f32); 3]>, (x, z): (f32, f32), end: (f32, f32)) -> Vec<(f32, f32)> {
    if x < DOOR.0 {
        return vec![end];
    }
    let mut path = Vec::new();
    if (LOWER - 24.0..LOWER).contains(&z) {
        path.push((x, CORRIDOR));
    } else if let Some(out) = out {
        path.extend([(out[0].0, z), out[0]]);
    }
    let turns = (end.0 + 8.0, end.1 * 0.6 + review::STEP.1 * 0.4);
    path.extend([DOOR, turns, end]);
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

/// Whether it has a cup in its hand: at the cart, and at the desk when the cart is full.
fn drinks(man: &Man, worker: &super::Worker) -> bool {
    let at_desk = man.seated && !worker.kept && !worker.limited && man.idle.is_some();
    worker.rests() && (man.tea.is_some() || at_desk) && (man.called() || !man.walks())
}

/// How a worker holds itself.
pub fn pose(man: &Man, worker: &super::Worker, time: f32) -> Pose {
    let doing = match worker.state {
        // Whoever works goes on with it on the laptop in its hands.
        State::Working if man.carries && !worker.limited => Doing::Types,
        State::Needs if man.called() && !man.walks() && !worker.limited => Doing::Asks,
        _ if man.walks() || man.called() => Doing::Stands,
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
        walks: man.walk.strides(),
        cup: drinks(man, worker),
        blinks: time % 3.7 < 0.13,
        time,
    }
}
