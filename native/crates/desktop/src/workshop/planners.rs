//! Who is in the planning rooms and what they do there. A card hangs where it hung until the real task changes its
//! state; then the helper who has it walks to the board, takes it down and carries it to its new column.

use super::building::Plan;
use super::facts::Who;
use super::planning::{self, Board, Card, Column, SEATS};
use super::walker::{Trip, Walker};
use crate::pane::Kind;
use std::collections::HashMap;
use std::f32::consts::PI;

/// How long a hand is at a card to take it down or hang it up.
pub const REACH: f32 = 0.7;
/// How people walk here, and the little figures.
const PEOPLE: Trip = Trip {
    time: 2.0,
    pace: (17.0, 24.0),
};
const SMALL: Trip = Trip {
    time: 1.6,
    pace: (30.0, 64.0),
};

/// What somebody in a planning room does at this moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Does {
    Stands,
    /// At the small computer on the table.
    Types,
    Talks,
    /// One hand up: its task waits for the person.
    Asks,
    /// A hand at a card, this high.
    Reaches(f32),
}

/// One of them, as the picture needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figure {
    pub who: Who,
    pub kind: Kind,
    /// Whether it is the lead of the run.
    pub lead: bool,
    pub x: f32,
    pub z: f32,
    pub looks: f32,
    pub walks: bool,
    pub does: Does,
}

/// A card that is off the board: where its middle is, how it is turned, and how high it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lifted {
    pub at: [f32; 3],
    pub turned: f32,
    pub high: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Job {
    /// At the table.
    Rests,
    /// On the way in from the door, or back from the board.
    Comes,
    /// On the way to the card, which goes to this column.
    Fetches(Column),
    Takes(Column, f32),
    Carries(Column),
    Places(Column, f32),
    /// On the way out: its task needs nobody any more.
    Leaves,
}

impl Job {
    fn lifts(self) -> bool {
        matches!(self, Self::Takes(..) | Self::Carries(_) | Self::Places(..))
    }
}

/// Whoever has one card.
#[derive(Debug, Clone)]
struct Carrier {
    card: u64,
    seat: usize,
    walk: Walker,
    job: Job,
}

/// One planning room.
#[derive(Debug, Clone, Default)]
struct Group {
    /// The column each card hangs in.
    shown: HashMap<u64, Column>,
    crew: Vec<Carrier>,
    at: (f32, f32),
}

/// All planning rooms, by run.
#[derive(Debug, Default)]
pub struct Planners {
    groups: HashMap<u64, Group>,
    tall: bool,
}

fn trip(tall: bool) -> Trip {
    if tall {
        PEOPLE
    } else {
        SMALL
    }
}

impl Group {
    fn free_seat(&self) -> Option<usize> {
        (0..SEATS).find(|seat| !self.crew.iter().any(|one| one.seat == *seat))
    }

    /// The cards that hang in a column, from the top.
    fn hung<'a>(&'a self, board: &'a Board, column: Column) -> impl Iterator<Item = &'a Card> {
        board.cards.iter().filter(move |card| {
            let lifted = self
                .crew
                .iter()
                .any(|one| one.card == card.key && one.job.lifts());
            !lifted && self.column(card) == column
        })
    }

    fn column(&self, card: &Card) -> Column {
        self.shown.get(&card.key).copied().unwrap_or(card.column)
    }

    /// Where a card hangs now, and how high it is.
    fn hangs(&self, board: &Board, card: &Card) -> ([f32; 3], f32) {
        let column = self.column(card);
        let count = self.hung(board, column).count();
        let row = self.hung(board, column).position(|one| one.key == card.key);
        planning::slot(self.at.0, self.at.1, column, row.unwrap_or(count), count)
    }

    /// Where a card will hang in the column it goes to: under the last one.
    fn goes(&self, board: &Board, to: Column) -> ([f32; 3], f32) {
        let count = self.hung(board, to).count();
        planning::slot(self.at.0, self.at.1, to, count, count + 1)
    }

    /// Somebody new for a card: at the table at once, or in by the door.
    fn join(&mut self, card: u64, seat: usize, tall: bool, late: bool) {
        let (x, z) = self.at;
        let (sx, sz, looks) = planning::seat(x, z, seat, tall);
        let mut one = Carrier {
            card,
            seat,
            walk: Walker::at((sx, sz), looks),
            job: Job::Rests,
        };
        if late {
            one.walk.put(planning::door(x, z)[0]);
            one.walk
                .go(planning::from_door(x, z, seat, tall), trip(tall), 0.0);
            one.job = Job::Comes;
        }
        self.crew.push(one);
    }

    /// Takes over what the tasks did: who is needed, and which card has to go where.
    fn follow(&mut self, board: &Board, tall: bool, still: bool, late: bool) {
        let known = |key: u64| board.cards.iter().any(|card| card.key == key);
        self.shown.retain(|key, _| known(*key));
        self.crew.retain(|one| known(one.card));
        let (x, z) = self.at;
        for card in &board.cards {
            let shown = *self.shown.entry(card.key).or_insert(card.column);
            let moved = shown != card.column;
            if still {
                self.shown.insert(card.key, card.column);
                continue;
            }
            let has = self.crew.iter().any(|one| one.card == card.key);
            if (moved || card.held) && !has {
                match self.free_seat() {
                    Some(seat) => self.join(card.key, seat, tall, late),
                    // Nobody has a hand free: the card is hung where it belongs.
                    None if moved => {
                        self.shown.insert(card.key, card.column);
                    }
                    None => {}
                }
            }
            let Some(one) = self.crew.iter_mut().find(|one| one.card == card.key) else {
                continue;
            };
            if one.job != Job::Rests {
                continue;
            }
            if moved {
                let end = planning::before(x, z, shown);
                one.walk.go(
                    planning::to_board(x, z, one.seat, tall, end),
                    trip(tall),
                    0.0,
                );
                one.job = Job::Fetches(card.column);
            } else if !card.held {
                let [out, inside] = planning::door(x, z);
                one.walk.go(vec![inside, out], trip(tall), 0.0);
                one.job = Job::Leaves;
            }
        }
        if still {
            self.settle(board, tall);
        }
    }

    /// Everybody is where they belong, at once.
    fn settle(&mut self, board: &Board, tall: bool) {
        let held = |key: u64| board.cards.iter().any(|card| card.key == key && card.held);
        self.crew.retain(|one| held(one.card));
        let (x, z) = self.at;
        for card in board.cards.iter().filter(|card| card.held) {
            let has = self.crew.iter().any(|one| one.card == card.key);
            if let Some(seat) = self.free_seat().filter(|_| !has) {
                self.join(card.key, seat, tall, false);
            }
        }
        for one in &mut self.crew {
            let (sx, sz, looks) = planning::seat(x, z, one.seat, tall);
            one.walk.put((sx, sz));
            (one.walk.heading, one.job) = (looks, Job::Rests);
        }
    }

    fn step(&mut self, dt: f32, tall: bool) {
        let (x, z) = self.at;
        for one in &mut self.crew {
            let front = match one.job {
                Job::Rests | Job::Comes | Job::Leaves => planning::seat(x, z, one.seat, tall).2,
                _ => PI,
            };
            one.walk.step(dt, front);
            let there = !one.walk.walks();
            one.job = match one.job {
                Job::Comes if there => Job::Rests,
                Job::Fetches(to) if there => Job::Takes(to, 0.0),
                Job::Takes(to, age) if age + dt >= REACH => {
                    one.walk
                        .go(vec![planning::before(x, z, to)], trip(tall), 0.0);
                    Job::Carries(to)
                }
                Job::Takes(to, age) => Job::Takes(to, age + dt),
                Job::Carries(to) if there => Job::Places(to, 0.0),
                Job::Places(to, age) if age + dt >= REACH => {
                    self.shown.insert(one.card, to);
                    one.walk
                        .go(planning::to_seat(x, z, one.seat, tall), trip(tall), 0.0);
                    Job::Comes
                }
                Job::Places(to, age) => Job::Places(to, age + dt),
                other => other,
            };
        }
        self.crew
            .retain(|one| one.job != Job::Leaves || one.walk.walks());
    }

    /// Where the hands of somebody are who carries a card.
    fn hands(one: &Carrier, tall: bool) -> [f32; 3] {
        let (s, c) = one.walk.heading.sin_cos();
        let (up, out) = if tall { (16.2, 4.6) } else { (6.4, 4.0) };
        [one.walk.x + s * out, up, one.walk.z + c * out]
    }

    fn lifted(&self, board: &Board, card: &Card, tall: bool) -> Option<Lifted> {
        let one = self.crew.iter().find(|one| one.card == card.key)?;
        let hands = Self::hands(one, tall);
        let between = |from: [f32; 3], to: [f32; 3], part: f32| {
            let part = super::picture::spring(part).clamp(0.0, 1.0);
            [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * part)
        };
        let (at, high) = match one.job {
            Job::Takes(_, age) => {
                let (from, high) = self.hangs_lifted(board, card);
                (between(from, hands, age / REACH), high)
            }
            Job::Carries(_) => (hands, planning::CARD.1),
            Job::Places(to, age) => {
                let (end, high) = self.goes(board, to);
                (between(hands, end, age / REACH), high)
            }
            _ => return None,
        };
        Some(Lifted {
            at,
            turned: one.walk.heading,
            high,
        })
    }

    /// Where a card hung before it was taken down: at the end of what still hangs in its column.
    fn hangs_lifted(&self, board: &Board, card: &Card) -> ([f32; 3], f32) {
        let column = self.column(card);
        let before = |one: &&Card| {
            let at = |key: u64| board.cards.iter().position(|c| c.key == key);
            at(one.key) < at(card.key)
        };
        let row = self.hung(board, column).filter(before).count();
        let count = self.hung(board, column).count() + 1;
        planning::slot(self.at.0, self.at.1, column, row, count)
    }

    fn figure(&self, board: &Board, one: &Carrier) -> Option<Figure> {
        let card = board.cards.iter().find(|card| card.key == one.card)?;
        let does = match one.job {
            Job::Takes(..) => Does::Reaches(self.hangs_lifted(board, card).0[1]),
            Job::Places(to, _) => Does::Reaches(self.goes(board, to).0[1]),
            Job::Rests if card.asks => Does::Asks,
            Job::Rests if card.held && card.column == Column::Working => Does::Types,
            _ => Does::Stands,
        };
        Some(Figure {
            who: Who {
                session: board.key,
                helper: Some(card.key),
            },
            kind: card.kind,
            lead: false,
            x: one.walk.x,
            z: one.walk.z,
            looks: one.walk.heading,
            walks: one.walk.strides(),
            does,
        })
    }
}

impl Planners {
    /// Follows the runs: which have a room, and what changed on their boards. `still` puts everything in place at once.
    pub fn follow(&mut self, boards: &[Board], plan: &Plan, tall: bool, still: bool) {
        self.tall = tall;
        for (at, board) in boards.iter().enumerate() {
            let Some(spot) = plan.spots.iter().find(|spot| spot.board == Some(at)) else {
                continue;
            };
            // Whoever is in a room when it is first seen stands at the table; a later one comes in by the door.
            let late = self.groups.contains_key(&board.key);
            let group = self.groups.entry(board.key).or_default();
            if group.at != (spot.x, spot.z) {
                group.at = (spot.x, spot.z);
                group.settle(board, tall);
            }
            group.follow(board, tall, still, late);
        }
        self.groups
            .retain(|key, _| boards.iter().any(|board| board.key == *key));
    }

    pub fn step(&mut self, dt: f32) {
        for group in self.groups.values_mut() {
            group.step(dt, self.tall);
        }
    }

    /// Whether somebody walks or has a hand at a card.
    pub fn moves(&self) -> bool {
        let busy = |group: &Group| group.crew.iter().any(|one| one.job != Job::Rests);
        self.groups.values().any(busy)
    }

    /// Where a card hangs and how high it is; None while somebody has it in their hands.
    pub fn hangs(&self, board: &Board, card: &Card) -> Option<([f32; 3], f32)> {
        let group = self.groups.get(&board.key)?;
        let lifted = |one: &Carrier| one.card == card.key && one.job.lifts();
        (!group.crew.iter().any(lifted)).then(|| group.hangs(board, card))
    }

    /// The card while it is off the board.
    pub fn lifted(&self, board: &Board, card: &Card) -> Option<Lifted> {
        self.groups.get(&board.key)?.lifted(board, card, self.tall)
    }

    /// The lead of a run and whoever has one of its cards.
    pub fn people(&self, board: &Board) -> Vec<Figure> {
        let Some(group) = self.groups.get(&board.key) else {
            return Vec::new();
        };
        let (x, z, looks) = planning::lead(group.at.0, group.at.1);
        let lead = Figure {
            who: Who::lead(board.key),
            kind: board.lead,
            lead: true,
            x,
            z,
            looks,
            walks: false,
            does: if board.talks {
                Does::Talks
            } else {
                Does::Stands
            },
        };
        let crew = group.crew.iter();
        let crew = crew.filter_map(|one| group.figure(board, one));
        std::iter::once(lead).chain(crew).collect()
    }
}
