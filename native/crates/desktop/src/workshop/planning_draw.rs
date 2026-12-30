//! Draws what moves in the planning rooms: the cards on their boards and in the hands that carry them, and who is in
//! the room.

use super::blocks::{chance, Blocks, Place};
use super::camera::Sight;
use super::people::{self, Doing, Pose};
use super::persons::{self, Flesh};
use super::picture::{notebook, Moment};
use super::planners::{Does, Figure, Lifted};
use super::planning::{legible, table_top, Card, Column, CARD, INK};
use crate::pane::Kind;

/// A card that waits for the person, and its frame.
const ASKS: (u32, u32) = (0xff_e3df, 0xc9_3a2b);
const DONE: u32 = 0xdf_f3e7;
const WAITS: u32 = 0xff_f6d8;
const PLAIN: u32 = 0xff_ffff;
const NOTE: u32 = 0x8f_a39b;
/// Nearer than this to the eyes somebody is not drawn.
pub const TOO_NEAR: f32 = 9.0;
/// How thick a card is.
const THICK: f32 = 0.25;

fn paper(card: &Card) -> u32 {
    match card.column {
        _ if card.asks => ASKS.0,
        Column::Done => DONE,
        Column::Waiting => WAITS,
        Column::Working | Column::Checking => PLAIN,
    }
}

/// The colour of the agent that has the card.
fn mark(kind: Kind) -> u32 {
    match kind {
        Kind::Claude | Kind::Shell => 0xd9_7757,
        Kind::Codex => 0x10_a37f,
        Kind::Antigravity => 0x42_85f4,
    }
}

/// A card on the board. Its words are strokes from far away; `read` leaves them out, for the words are printed on
/// it then.
fn hung(out: &mut Blocks, card: &Card, ([x, y, z], high): ([f32; 3], f32), read: bool) {
    let at = Place::HERE.moved(x, y - high / 2.0, z);
    let half = CARD.0 / 2.0;
    out.solid(&at, [-half, 0.0, 0.0, CARD.0, high, THICK], paper(card));
    if card.asks {
        for edge in [
            [-half, 0.0, THICK, CARD.0, 0.3, 0.08],
            [-half, high - 0.3, THICK, CARD.0, 0.3, 0.08],
            [-half, 0.0, THICK, 0.3, high, 0.08],
            [half - 0.3, 0.0, THICK, 0.3, high, 0.08],
        ] {
            out.solid(&at, edge, ASKS.1);
        }
    }
    let top = (high - 1.9).max(0.3);
    out.solid(
        &at,
        [-half + 1.2, top, THICK, 1.1, 1.1, 0.1],
        mark(card.kind),
    );
    if read {
        return;
    }
    let long = 8.0 + chance((card.key % 97) as f32) * 11.0;
    out.solid(&at, [-half + 3.2, top + 0.2, THICK, long, 0.7, 0.08], INK);
    if high > 3.0 {
        let line = [-half + 1.2, 0.8, THICK, long * 0.7, 0.45, 0.08];
        out.solid(&at, line, NOTE);
    }
}

/// A card in somebody's hands, or between them and the board.
fn carried(out: &mut Blocks, card: &Card, lifted: &Lifted) {
    let [x, y, z] = lifted.at;
    let at = Place::HERE.moved(x, y, z).turned(lifted.turned);
    let (half, high) = (CARD.0 / 2.0, lifted.high);
    let size = [-half, -high / 2.0, -THICK / 2.0, CARD.0, high, THICK];
    out.solid(&at, size, paper(card));
}

fn person(moment: &Moment, solid: &mut Blocks, flesh: &mut Flesh, one: &Figure) {
    let near = (one.x - moment.camera.x).hypot(one.z - moment.camera.z) < TOO_NEAR;
    if near && moment.camera.inside > 0.5 {
        return;
    }
    let tall = moment.style.people();
    let at = Place::HERE.moved(one.x, 0.0, one.z).turned(one.looks);
    if one.does == Does::Types && !one.walks {
        let before = if tall { 6.6 } else { 7.0 };
        notebook(solid, &at.moved(0.0, table_top(tall), before));
    }
    if tall {
        if let Some(member) = moment.staff.get(one.who) {
            persons::person(flesh, member, &moment.staff.cup, &at);
        }
        return;
    }
    let own = (one.who.helper.unwrap_or(one.who.session) % 17) as f32;
    let pose = Pose {
        doing: match one.does {
            Does::Types => Doing::Types,
            Does::Talks => Doing::Talks,
            Does::Asks | Does::Reaches(_) => Doing::Asks,
            Does::Stands => Doing::Stands,
        },
        walks: one.walks,
        time: moment.time + own * 1.3,
        ..Pose::default()
    };
    let body = at.moved(0.0, 0.3, 0.0);
    let body = if one.lead { body } else { body.sized(0.7) };
    people::person(solid, body, one.kind, &pose);
}

/// Everything of the planning rooms that this moment has.
pub fn draw(moment: &Moment, sight: &Sight, solid: &mut Blocks, flesh: &mut Flesh) {
    let eye = (moment.camera.x, moment.camera.z);
    // Only the board of the room the person stands in is read.
    let within = moment.camera.inside > 0.5;
    let here = moment.plan.board_at(eye.0, eye.1).filter(|_| within);
    for (at, board) in moment.plans.iter().enumerate() {
        let read =
            |card: [f32; 3]| here == Some(at) && legible(eye, card, moment.high, sight.glass[2]);
        for card in &board.cards {
            if let Some(hangs) = moment.planners.hangs(board, card) {
                hung(solid, card, hangs, read(hangs.0));
            } else if let Some(lifted) = moment.planners.lifted(board, card) {
                carried(solid, card, &lifted);
            }
        }
        for one in moment.planners.people(board) {
            person(moment, solid, flesh, &one);
        }
    }
}
