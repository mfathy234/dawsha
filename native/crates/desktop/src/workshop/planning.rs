//! A planning room: the long board of one Orchestrator run with a card for every task, the table its helpers stand at
//! and the place of its lead. The room only shows the run; nothing in it decides anything.

use super::building::{AISLE, CORRIDOR};
use super::looks::{Mason, Style};
use super::sign::Sign;
use crate::pane::Kind;
use std::f32::consts::PI;

/// The most runs that get a room, and the most cards one board shows.
pub const BOARDS: usize = 3;
pub const CARDS: usize = 32;
/// The board, from the left back corner of its room: where it starts, how wide it is, how high it hangs and how high
/// it is, and how far its face stands from the wall.
const LEFT: f32 = 30.0;
const WIDE: f32 = 120.0;
const LOW: f32 = 8.7;
const HIGH: f32 = 27.7;
pub const FACE: f32 = 4.2;
const COLUMN: f32 = WIDE / 4.0;
/// A card: how wide and high, the top of the first one, and from one to the next.
pub const CARD: (f32, f32) = (26.0, 4.2);
const FIRST: f32 = 31.4;
const PITCH: f32 = 4.7;
const ROWS: f32 = 21.6;
/// How far before the wall somebody stands who takes a card.
const BEFORE: f32 = 12.5;
/// The middle of the table, and half of its width and depth.
const TABLE: (f32, f32) = (52.0, 40.0);
const HALF: (f32, f32) = (12.0, 7.0);
/// How high the table is for people and for the little figures.
const TOPS: (f32, f32) = (14.7, 5.3);
pub const SEATS: usize = 4;
const WHITE: u32 = 0xf7_f6f1;
const LINE: u32 = 0xc9_c6bd;
pub const INK: u32 = 0x16_302c;

/// Where a card hangs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    Waiting,
    Working,
    Checking,
    Done,
}

impl Column {
    pub const ALL: [Self; 4] = [Self::Waiting, Self::Working, Self::Checking, Self::Done];

    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Working => "Working",
            Self::Checking => "Checking",
            Self::Done => "Done",
        }
    }

    fn at(self) -> f32 {
        match self {
            Self::Waiting => 0.0,
            Self::Working => 1.0,
            Self::Checking => 2.0,
            Self::Done => 3.0,
        }
    }
}

/// One task of a run, as its card tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub key: u64,
    pub title: String,
    /// The line under the title.
    pub note: String,
    pub column: Column,
    pub kind: Kind,
    /// Whether it waits for the person's answer.
    pub asks: bool,
    /// Whether an agent has it now.
    pub held: bool,
}

/// One run and its cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub key: u64,
    /// The id of the run.
    pub run: String,
    /// The project it works on.
    pub name: String,
    pub lead: Kind,
    /// Whether its lead plans or asks now.
    pub talks: bool,
    pub cards: Vec<Card>,
}

/// What cannot be walked through in a planning room at `x` and `z`: the board and the table.
pub fn solid(x: f32, z: f32) -> [[f32; 4]; 2] {
    let (tx, tz) = (x + TABLE.0, z + TABLE.1);
    [
        [x + LEFT - 1.0, z, x + LEFT + WIDE + 1.0, z + FACE + 0.5],
        [tx - HALF.0, tz - HALF.1, tx + HALF.0, tz + HALF.1],
    ]
}

/// How high the table is.
pub fn table_top(tall: bool) -> f32 {
    if tall {
        TOPS.0
    } else {
        TOPS.1
    }
}

/// Everything that stands still in the room: the board with its four names, the table and what lies on it.
pub fn furnish(m: &mut Mason, style: &dyn Style, x: f32, z: f32) {
    let trim = style.trim();
    style.rug(m, x + 91.0, z, style.lounge_rug());
    let left = x + LEFT;
    m.b(
        [
            left - 1.0,
            LOW - 1.0,
            z + FACE - 1.2,
            WIDE + 2.0,
            HIGH + 2.0,
            0.9,
        ],
        trim,
    );
    m.b([left, LOW, z + FACE - 0.9, WIDE, HIGH, 0.9], WHITE);
    for leg in [6.0, WIDE - 7.4] {
        m.b([left + leg, 0.0, z + FACE - 1.1, 1.4, LOW - 1.0, 0.8], trim);
        m.b([left + leg - 1.6, 0.0, z + FACE - 2.4, 4.6, 0.6, 5.0], trim);
    }
    m.b([left + 40.0, LOW - 0.6, z + FACE, 40.0, 0.6, 1.8], trim);
    m.b([left + 1.5, 32.4, z + FACE, WIDE - 3.0, 0.25, 0.1], LINE);
    for column in Column::ALL {
        let from = left + COLUMN * column.at();
        if column != Column::Waiting {
            m.b(
                [from - 0.15, LOW + 1.0, z + FACE, 0.3, HIGH - 2.0, 0.1],
                LINE,
            );
        }
        let middle = [from + COLUMN / 2.0, 33.2, z + FACE];
        Sign::name(m, column.name(), middle, 0.36, INK);
    }
    table(m, style, x + TABLE.0, z + TABLE.1);
}

fn table(m: &mut Mason, style: &dyn Style, x: f32, z: f32) {
    let top = table_top(style.people());
    let wood = style.wood().first().copied().unwrap_or(0xb0_8a62);
    let trim = style.trim();
    m.b(
        [
            x - HALF.0,
            top - 1.0,
            z - HALF.1,
            HALF.0 * 2.0,
            1.0,
            HALF.1 * 2.0,
        ],
        wood,
    );
    for (dx, dz) in [(-10.6, -5.6), (9.4, -5.6), (-10.6, 4.4), (9.4, 4.4)] {
        m.b([x + dx, 0.0, z + dz, 1.2, top - 1.0, 1.2], trim);
    }
    m.b([x - 2.6, top, z - 3.2, 5.0, 0.12, 6.4], WHITE);
    m.b([x + 1.0, top + 0.1, z - 1.6, 5.0, 0.12, 6.4], 0xff_f6d8);
    m.b([x - 0.8, top, z + 3.6, 1.6, 2.0, 1.6], 0xef_e6d6);
}

/// Where the lead of a run stands, and where it looks: across the board into the room.
pub fn lead(x: f32, z: f32) -> (f32, f32, f32) {
    (x + 22.0, z + 15.0, 0.55)
}

/// A place at the table, and where whoever stands there looks: across it.
pub fn seat(x: f32, z: f32, at: usize, tall: bool) -> (f32, f32, f32) {
    let side = if at % 2 == 0 { -6.5 } else { 6.5 };
    let far = HALF.1 + if tall { 4.5 } else { 3.0 };
    if at < 2 {
        (x + TABLE.0 + side, z + TABLE.1 - far, 0.0)
    } else {
        (x + TABLE.0 + side, z + TABLE.1 + far, PI)
    }
}

/// Where somebody stands before a column of the board.
pub fn before(x: f32, z: f32, column: Column) -> (f32, f32) {
    (x + LEFT + COLUMN * (column.at() + 0.5), z + BEFORE)
}

/// The way from a place at the table to one before the board, round the table for those who stand behind it.
pub fn to_board(x: f32, z: f32, at: usize, tall: bool, end: (f32, f32)) -> Vec<(f32, f32)> {
    if at < 2 {
        return vec![end];
    }
    let (_, far, _) = seat(x, z, at, tall);
    let round = x + TABLE.0 + if at % 2 == 0 { -17.0 } else { 17.0 };
    vec![(round, far), (round, z + 22.0), end]
}

/// The way back to it.
pub fn to_seat(x: f32, z: f32, at: usize, tall: bool) -> Vec<(f32, f32)> {
    let (sx, sz, _) = seat(x, z, at, tall);
    if at < 2 {
        return vec![(sx, sz)];
    }
    let round = x + TABLE.0 + if at % 2 == 0 { -17.0 } else { 17.0 };
    vec![(round, z + 22.0), (round, sz), (sx, sz)]
}

/// Where one comes into the room: in the corridor before its door, and just inside it.
pub fn door(x: f32, z: f32) -> [(f32, f32); 2] {
    [(x + AISLE, CORRIDOR), (x + AISLE, z + 54.0)]
}

/// From just inside the door to a place at the table.
pub fn from_door(x: f32, z: f32, at: usize, tall: bool) -> Vec<(f32, f32)> {
    let (sx, sz, _) = seat(x, z, at, tall);
    let inside = door(x, z)[1];
    if at >= 2 {
        return vec![inside, (sx, sz)];
    }
    let round = x + TABLE.0 + 17.0;
    vec![inside, (round, z + 50.0), (round, sz), (sx, sz)]
}

/// The middle of the card in `row` of the `count` cards of a column, and how high the card is. Cards come closer
/// together where a column is full.
pub fn slot(x: f32, z: f32, column: Column, row: usize, count: usize) -> ([f32; 3], f32) {
    let pitch = (ROWS / count.max(1) as f32).min(PITCH);
    let high = (pitch - 0.5).min(CARD.1);
    let top = FIRST - row as f32 * pitch;
    let middle = x + LEFT + COLUMN * (column.at() + 0.5);
    ([middle, top - high / 2.0, z + FACE], high)
}

/// Where the person stands to see the room, or the board from close by: the place, where they look and how far up.
pub fn stand(x: f32, z: f32, close: bool) -> ((f32, f32), f32, f32) {
    if close {
        ((x + LEFT + WIDE / 2.0, z + 50.0), PI, 0.02)
    } else {
        ((x + 150.0, z + 52.0), -2.3, -0.04)
    }
}

/// The middle of the board on the floor, for whoever asks whether the person stands before it.
pub fn middle(x: f32, z: f32) -> (f32, f32) {
    (x + LEFT + WIDE / 2.0, z + FACE)
}
