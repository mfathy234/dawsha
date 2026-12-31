//! A planning room: the long board of one Orchestrator run with a card for every task, the table its helpers stand at
//! and the place of its lead. The room only shows the run; nothing in it decides anything.

use super::building::{AISLE, CORRIDOR};
use super::looks::{Mason, Style};
use crate::pane::Kind;
use std::f32::consts::PI;

/// The most runs that get a room, and the most cards one board shows.
pub const BOARDS: usize = 3;
pub const CARDS: usize = 32;
/// The board, from the left back corner of its room: where it starts, how wide it is, how high it hangs and how high
/// it is, and how far its face stands from the wall.
pub(super) const LEFT: f32 = 30.0;
const WIDE: f32 = 120.0;
const LOW: f32 = 8.7;
const HIGH: f32 = 27.7;
pub const FACE: f32 = 6.4;
pub(super) const COLUMN: f32 = WIDE / 4.0;
/// A card: how wide and high, the top of the first one, and from one to the next.
pub const CARD: (f32, f32) = (26.0, 4.2);
const FIRST: f32 = 31.4;
const PITCH: f32 = 4.7;
const ROWS: f32 = 21.6;
/// How far before the wall somebody stands who takes a card.
const BEFORE: f32 = 14.7;
/// What is left free beside the board for whoever stands to see all of it: straight before it, and from the side,
/// where looking down brings its upper corners nearer to the edge.
const BESIDE: (f32, f32) = (17.0, 9.0);
/// What is left free from the middle of the lead to the left edge of that picture.
const LEAD_FREE: f32 = 9.0;
/// How high the title on a card is and the line under it, and how far their tops are under the top of the card.
pub const TITLE: (f32, f32) = (1.7, 0.35);
pub const NOTE: (f32, f32) = (1.15, 2.45);
/// Where the words start on a card, from its left edge, and what stays free at its right.
pub const WORDS: (f32, f32) = (3.2, 0.8);
/// The smallest title that can be read, in pixels.
const SMALLEST: f32 = 7.0;
/// The middle of the table, and half of its width and depth. It stands at the right, where whoever looks at the
/// board from the front of the room sees it and who is at it beside the last column, not before the cards.
const TABLE: (f32, f32) = (134.0, 36.0);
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

    pub(super) fn at(self) -> f32 {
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
    for column in Column::ALL {
        let from = left + COLUMN * column.at();
        if column != Column::Waiting {
            m.b(
                [from - 0.15, LOW + 1.0, z + FACE, 0.3, HIGH - 2.0, 0.1],
                LINE,
            );
        }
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

/// Where the lead stands beside the left end of the board, turned toward it.
pub fn lead(x: f32, z: f32) -> (f32, f32, f32) {
    (x + LEFT - 6.5, z + 10.0, 0.55)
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
    let side = match column {
        Column::Waiting | Column::Checking => 9.0,
        Column::Working | Column::Done => -9.0,
    };
    (x + LEFT + COLUMN * (column.at() + 0.5) + side, z + BEFORE)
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
    let round = x + TABLE.0 - 17.0;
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

/// A place to stand and see the whole board from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stand {
    pub at: (f32, f32),
    pub heading: f32,
    pub tilt: f32,
    /// How much has to be seen to each side at one step away, for the board to be in the picture from end to end.
    pub wide: f32,
}

/// Where the person stands to see the room, near its front and a little to one side, or straight before the board.
/// Both look at the middle of the board as it is seen from there, and see it from end to end.
pub fn stand(x: f32, z: f32, close: bool) -> Stand {
    let middle = x + LEFT + WIDE / 2.0;
    let (at, tilt, beside) = if close {
        ((middle, z + 55.0), 0.02, BESIDE.0)
    } else {
        ((middle + 12.0, z + 55.5), -0.12, BESIDE.1)
    };
    // How far each end of the board lies to the left of straight ahead.
    let turned = |end: f32| (at.0 - end).atan2(at.1 - z - FACE);
    // The lead stands before the board's left end, nearer to the eyes, so they reach farther out than the board.
    let (lead_x, lead_z, _) = lead(x, z);
    let lead_end = (at.0 - lead_x + LEAD_FREE).atan2(at.1 - lead_z - 3.0);
    let left = turned(x + LEFT - beside).max(lead_end);
    let right = turned(x + LEFT + WIDE + beside);
    Stand {
        at,
        heading: PI + (left + right) / 2.0,
        tilt,
        wide: ((left - right) / 2.0).tan(),
    }
}

/// The ends of the board, low and high, for whoever asks whether all of it is seen.
#[cfg(test)]
pub fn corners(x: f32, z: f32) -> [[f32; 3]; 4] {
    let (left, right) = (x + LEFT, x + LEFT + WIDE);
    [
        [left, LOW, z + FACE],
        [left, LOW + HIGH, z + FACE],
        [right, LOW, z + FACE],
        [right, LOW + HIGH, z + FACE],
    ]
}

/// How far from a card its words can be read, in a picture `high` pixels high whose lens sees `lens` up and down at
/// one step away.
fn reads(high: f32, lens: f32) -> f32 {
    TITLE.0 * high / (2.0 * lens.max(0.1) * SMALLEST)
}

/// Whether the words of the card that hangs at `card` can be read from `eye`. Then they are printed on it; from
/// farther away it shows strokes.
pub fn legible(eye: (f32, f32), card: [f32; 3], high: f32, lens: f32) -> bool {
    (card[0] - eye.0).hypot(card[2] - eye.1) < reads(high, lens)
}

/// The table, from corner to corner, for whoever asks what it hides.
pub fn table_box(x: f32, z: f32, tall: bool) -> ([f32; 3], [f32; 3]) {
    let (tx, tz) = (x + TABLE.0, z + TABLE.1);
    (
        [tx - HALF.0, 0.0, tz - HALF.1],
        [tx + HALF.0, table_top(tall), tz + HALF.1],
    )
}

/// The middle of the board on the floor, for whoever asks whether the person stands before it.
pub fn middle(x: f32, z: f32) -> (f32, f32) {
    (x + LEFT + WIDE / 2.0, z + FACE)
}
