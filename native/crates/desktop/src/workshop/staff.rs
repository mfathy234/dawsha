//! Who the people of the white office are, and how each holds itself now. A body is made once for a session or a
//! helper and kept while it is there; a change of pose goes softly, on the spring of the whole app.

use super::building::Plan;
use super::crew::{self, Crew, Man, Stand};
use super::facts::{Helper, Room, Who, Worker};
use super::figure::body::{self, joint, Body};
use super::figure::cast;
use super::figure::mesh::{self, Mesh};
use super::figure::pose::{self, Act, Around, Turns};
use super::people::{Doing, Pose};
use super::picture::spring;
use crate::pane::Kind;
use std::collections::HashMap;
use std::f32::consts::TAU;

/// Units of the building in one metre of a person.
pub const UNIT: f32 = 14.0;
/// How high a desk is and how far before the seat its keys lie, in metres. Then the same for the table helpers stand
/// at.
const DESK: (f32, f32) = (10.4 / UNIT, 0.575);
const TABLE: (f32, f32) = (14.7 / UNIT, 0.5);
/// Seconds a change of pose takes.
const CHANGE: f32 = 0.55;
/// Metres somebody of the usual height goes in one turn of the legs.
const STRIDE: f32 = 1.63;
/// Further than this in one step is not a walk: they were put somewhere else.
const JUMP: f32 = 30.0;

/// What somebody does at this moment, and where.
struct Now {
    who: Who,
    kind: Kind,
    helper: bool,
    act: Act,
    at: (f32, f32),
    time: f32,
    around: Around,
}

/// Somebody who is no session of the building, such as who stands in a planning room.
#[derive(Debug, Clone, Copy)]
pub struct Guest {
    pub who: Who,
    pub kind: Kind,
    /// Whether it is dressed as a helper: no jacket, the sleeves rolled.
    pub helper: bool,
    pub act: Act,
    pub at: (f32, f32),
    /// How high its hand reaches at a board, in units.
    pub reach: f32,
}

/// One person: the body, and the pose it is shown in.
pub struct Member {
    pub body: Body,
    pub shown: Turns,
    act: Act,
    /// The pose it left, and for how long.
    from: Turns,
    since: f32,
    last: (f32, f32),
    /// Metres it walked, which move its legs.
    walked: f32,
    seen: bool,
}

/// Everybody of the white office. Empty in every other look.
#[derive(Default)]
pub struct Staff {
    members: HashMap<Who, Member>,
    /// The cup they drink from.
    pub cup: Mesh,
}

fn around(seated: bool, beat: f32, id: u64) -> Around {
    Around {
        desk: DESK.0,
        keys: DESK.1,
        table: TABLE.0,
        table_keys: TABLE.1,
        seated,
        phase: 0.0,
        look: None,
        tuck: ((id % 5) as f32 - 2.0) * 0.07,
        beat,
        says: None,
        reach: 0.0,
    }
}

/// What the pose of the little figures is for a person.
fn act(pose: &Pose, seated: bool) -> Act {
    match pose.doing {
        _ if pose.walks => Act::Walk,
        Doing::Types if seated => Act::Type,
        Doing::Talks => Act::Talk,
        Doing::Asks => Act::Ask,
        Doing::Sleeps => Act::Sleep,
        Doing::Stretches if seated => Act::Stretch,
        _ if pose.cup => Act::Cup,
        _ if seated => Act::Rest,
        _ => Act::Stand,
    }
}

fn lead(worker: &Worker, man: &Man, time: f32) -> Now {
    let pose = crew::pose(man, worker, time);
    Now {
        who: Who::lead(worker.id),
        kind: worker.kind,
        helper: false,
        act: act(&pose, man.seated),
        at: (man.walk.x, man.walk.z),
        time: pose.time,
        around: Around {
            says: pose.says,
            ..around(man.seated, man.beat(), worker.id)
        },
    }
}

/// A guest keeps its own rhythm, by its number.
fn guest(guest: &Guest, time: f32) -> Now {
    let id = guest.who.helper.unwrap_or(guest.who.session);
    let own = (id % 17) as f32;
    Now {
        who: guest.who,
        kind: guest.kind,
        helper: guest.helper,
        act: guest.act,
        at: guest.at,
        time: time + own * 1.3,
        around: Around {
            reach: guest.reach / UNIT,
            ..around(false, own * 0.7, id)
        },
    }
}

/// Helpers type at their table and talk by turns, as the little figures do.
fn aide(helper: &Helper, who: Who, stand: &Stand, at: usize, time: f32) -> Now {
    let own = at as f32;
    let act = match at % 2 {
        _ if stand.walks => Act::Walk,
        0 => Act::Bench,
        _ => Act::Talk,
    };
    Now {
        who,
        kind: helper.kind,
        helper: true,
        act,
        at: (stand.x, stand.z),
        time: time + own * 2.3 + 1.1,
        around: around(false, own * 1.9 + 0.7, helper.key),
    }
}

impl Member {
    fn new(now: &Now) -> Self {
        let id = now.who.helper.unwrap_or(now.who.session);
        let body = body::build(&cast::spec(id, now.kind, now.helper));
        let shown = pose::solve(&body, now.act, now.time, &now.around);
        Self {
            body,
            shown,
            act: now.act,
            from: shown,
            since: CHANGE,
            last: now.at,
            walked: 0.0,
            seen: true,
        }
    }

    /// Goes on by `dt` towards what it does now. `still` puts it there at once.
    fn step(&mut self, now: &Now, dt: f32, still: bool) {
        self.seen = true;
        let far = (now.at.0 - self.last.0).hypot(now.at.1 - self.last.1);
        if far < JUMP {
            self.walked += far / UNIT;
        }
        self.last = now.at;
        if self.act != now.act {
            (self.from, self.since, self.act) = (self.shown, 0.0, now.act);
        }
        self.since = if still {
            CHANGE
        } else {
            (self.since + dt).min(CHANGE)
        };
        let around = Around {
            phase: self.walked * TAU / (STRIDE * self.body.scale),
            ..now.around
        };
        let to = pose::solve(&self.body, now.act, now.time, &around);
        self.shown = pose::blend(&self.from, &to, spring(self.since / CHANGE));
    }

    /// How high the seat of its chair is, in units.
    pub fn seat(&self) -> f32 {
        (self.body.seat - self.body.thigh) * UNIT
    }

    /// How high the top of its head is, in units.
    pub fn top(&self, seated: bool) -> f32 {
        let sunk = self.body.rest[joint::PELVIS][1] - self.body.seat;
        (self.body.tall - if seated { sunk } else { 0.0 }) * UNIT
    }
}

impl Staff {
    pub fn get(&self, who: Who) -> Option<&Member> {
        self.members.get(&who)
    }

    /// Nobody is here: another look was chosen.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether somebody is between two poses.
    pub fn moves(&self) -> bool {
        self.members.values().any(|member| member.since < CHANGE)
    }

    fn keep(&mut self, now: &Now, dt: f32, still: bool) {
        let member = self
            .members
            .entry(now.who)
            .or_insert_with(|| Member::new(now));
        member.step(now, dt, still);
    }

    /// Follows the crew and the guests: who came, who left, and what each does.
    pub fn follow(
        &mut self,
        rooms: &[Room],
        plan: &Plan,
        (crew, guests): (&Crew, &[Guest]),
        (time, dt): (f32, f32),
        still: bool,
    ) {
        if self.cup.count() == 0 {
            self.cup = mesh::cup(0xf4_f4ee, 0x4a_2f1e);
        }
        for member in self.members.values_mut() {
            member.seen = false;
        }
        for (room, held) in rooms.iter().enumerate() {
            for (desk, worker) in held.desks.iter().enumerate() {
                if let Some(man) = crew.men.get(&worker.id) {
                    self.keep(&lead(worker, man, time), dt, still);
                }
                let Some(desk) = plan.desk(room, desk) else {
                    continue;
                };
                let stands = crew.helpers(worker, desk);
                for (at, (helper, (who, stand))) in worker.helpers.iter().zip(stands).enumerate() {
                    self.keep(&aide(helper, who, &stand, at, time), dt, still);
                }
            }
        }
        for one in guests {
            self.keep(&guest(one, time), dt, still);
        }
        self.members.retain(|_, member| member.seen);
    }
}
