//! The person's own office at the left end of the corridor: a desk with a bell that calls everybody, a step for the one
//! whose turn it is, and a board with the tasks of each agent. It is made of the parts of the look the building has.

use super::blocks::{chance, mix, Blocks};
use super::building::{DEPTH, LOWER};
use super::facts::Room;
use super::looks::{steps, Glow, Lamp, Lights, Mason, Style};
use super::review::STEP;
use crate::frame::model::State;
use std::f32::consts::FRAC_PI_2;

/// How wide it is. It lies left of where the rooms start, so its places count down from 0.
pub const OFFICE: f32 = 150.0;
/// Where the bell stands, seen from who comes up to it.
pub const BELL: (f32, f32) = (-123.0, 64.0);
/// Where one goes in and out.
pub const DOOR: (f32, f32) = (-8.0, 71.0);
/// What cannot be walked through: left, back, right and front.
pub const SOLID: [[f32; 4]; 6] = [
    [-5.0, 0.0, -1.0, 63.0],
    [-5.0, 85.0, -1.0, DEPTH],
    [-OFFICE, 46.0, -116.0, 102.0],
    [-OFFICE, 0.0, -118.0, 12.0],
    [-22.0, 132.0, -6.0, 146.0],
    [-22.0, 0.0, -6.0, 12.0],
];
const WALL: u32 = 0x2f_4d6e;
const RUG: u32 = 0x3a_5a57;
const BRASS: u32 = 0xe8_c15a;
/// How high the desk is, and how much larger than those of the rooms.
const DESK: f32 = 12.7;
const LARGER: f32 = 1.22;
/// Under this hang the lamps of a roof, which would be between the eyes and who is looked at.
const HANGS: f32 = 38.0;

/// What everything in the office is painted with.
struct Paint {
    wall: u32,
    rail: u32,
    cap: u32,
}

fn paint(style: &dyn Style) -> Paint {
    Paint {
        wall: style.wall(WALL),
        rail: style.roof_colors().rail,
        cap: style.front_colors().cap,
    }
}

/// Everything that stands still in it, and its lights.
pub fn build(m: &mut Mason, style: &dyn Style, lights: &mut Lights) {
    let p = paint(style);
    floor(m, style);
    back(m, &p);
    style.art(m, -41.0);
    rug(m);
    desk(m, style);
    step(m, &p);
    style.plant(m, -14.0, 8.0);
    style.plant(m, -14.0, 138.0);
    style.books(m, 1.0 - OFFICE, 0.0, 5.0);
    glass(m, &p);
    let lamp = Lamp {
        at: [-104.0, 31.0, STEP.1],
        color: style.lamp(),
        bright: (0.3, 1.55),
        reach: 118.0,
    };
    // The first ones shine when there are more than the card can hold.
    lights.lamps.insert(0, lamp);
    lights.glows.push(Glow {
        at: [BELL.0 - 3.4, 16.0, BELL.1],
        size: 5.0,
        color: 0xff_5a48,
        strength: (0.2, 0.45),
    });
}

/// The boards or tiles of the look, from one wall to the other.
fn floor(m: &mut Mason, style: &dyn Style) {
    let mut laid = Mason::new(style.wood());
    for z in [0.0, 62.0, 124.0] {
        style.floor(&mut laid, -OFFICE, z, OFFICE);
    }
    let cut = laid.out.cut((-OFFICE, 0.0), (0.0, DEPTH - 1.0));
    m.out.0.extend_from_slice(&cut.0);
}

/// The back wall with its panelling, and the board on it.
fn back(m: &mut Mason, p: &Paint) {
    let left = -OFFICE;
    m.all(&[
        ([left - 3.0, 0.0, -3.0, OFFICE, 40.0, 3.0], p.wall),
        (
            [left, 0.0, -0.2, OFFICE - 3.0, 12.0, 0.8],
            mix(p.rail, 0, 0.12),
        ),
        ([left, 12.0, -0.2, OFFICE - 3.0, 1.0, 1.3], p.cap),
        ([left - 3.0, 40.0, -3.4, OFFICE + 3.0, 1.4, 4.0], p.cap),
        ([-111.0, 14.4, -0.1, 66.0, 21.6, 1.0], mix(p.rail, 0, 0.25)),
        ([-109.8, 15.6, 0.7, 63.6, 19.2, 0.4], 0x18_211f),
    ]);
    for i in steps(16) {
        let groove = [left + 5.0 + i * 9.0, 1.0, 0.5, 0.5, 11.0, 0.3];
        m.b(groove, mix(p.rail, 0, 0.35));
    }
}

/// What the board tells: a row for each agent, with the colour of its project and how far its tasks are.
pub fn board(out: &mut Blocks, rooms: &[Room]) {
    let here = &super::blocks::Place::HERE;
    let all = rooms
        .iter()
        .flat_map(|room| room.desks.iter().map(move |worker| (room.color, worker)));
    let count = all.clone().count();
    // Closer together where they would run off the board.
    let row = (17.4 / count.max(1) as f32).min(2.9);
    let by = row / 2.9;
    for (i, (color, worker)) in all.enumerate() {
        let (n, y) = (i as f32, 34.2 - (i + 1) as f32 * row + row * 0.24);
        let mark = [-107.5, y, 1.1, 2.0, 1.5 * by, 0.2];
        out.lit(here, mark, mix(color, 0xff_ffff, 0.15));
        let name = 13.0 + chance(n + 3.0) * 12.0;
        let line = [-103.6, y + 0.3 * by, 1.1, name, 0.8 * by, 0.2];
        out.lit(here, line, 0x8f_a39b);
        let track = [-74.0, y + 0.2 * by, 1.0, 25.0, by, 0.2];
        out.solid(here, track, 0x35_423e);
        let done = worker.done.min(worker.total);
        if done > 0 {
            let part = 25.0 * done as f32 / worker.total as f32;
            let needs = worker.state == State::Needs;
            let color = if needs { 0xf5_9a55 } else { 0x34_d399 };
            out.lit(here, [-74.0, y + 0.2 * by, 1.2, part, by, 0.2], color);
        }
    }
}

/// What everybody lines up on.
fn rug(m: &mut Mason) {
    m.all(&[
        ([-107.0, 0.3, 24.0, 86.0, 0.3, 100.0], mix(RUG, 0, 0.3)),
        ([-105.4, 0.5, 25.6, 82.8, 0.25, 96.8], RUG),
        (
            [-102.6, 0.7, 28.4, 77.2, 0.1, 91.2],
            mix(RUG, 0xf4_ddb8, 0.45),
        ),
        ([-101.6, 0.75, 29.4, 75.2, 0.1, 89.2], RUG),
    ]);
}

/// The desk of this look, larger than the others and turned to the door, with the bell and the name plate.
fn desk(m: &mut Mason, style: &dyn Style) {
    let mut light = Blocks::default();
    style.lamp_head(&mut light, 0.0, 0.0, true);
    m.at([1.0 - OFFICE, 0.0, 75.0], [FRAC_PI_2, 0.0, 0.0], |m| {
        m.larger(LARGER, |m| {
            style.desk(m, 0.0, 0.0, RUG);
            style.chair(m, 0.0, 0.0, 0x2b_2f36);
            style.lamp_stand(m, 0.0, 0.0);
            m.put(&light);
        });
    });
    m.at([BELL.0 - 3.4, DESK, BELL.1], [0.0; 3], |m| {
        m.b([-2.6, 0.0, -2.6, 5.2, 1.0, 5.2], 0x2b_3035);
        m.b([-2.2, 1.0, -2.2, 4.4, 0.4, 4.4], 0xc9_ced3);
        m.lit([-1.6, 1.4, -1.6, 3.2, 1.1, 3.2], 0xf0_4a3c);
    });
    m.at([-121.4, DESK, 87.0], [0.0; 3], |m| {
        m.b([-1.0, 0.0, -4.0, 1.6, 1.9, 8.0], style.plate());
        m.lit([0.6, 0.5, -3.2, 0.2, 0.9, 6.4], BRASS);
    });
}

fn step(m: &mut Mason, p: &Paint) {
    let (x, z) = STEP;
    m.b(
        [x - 9.0, 0.8, z - 9.0, 18.0, 2.2, 18.0],
        mix(p.rail, 0, 0.2),
    );
    m.b([x - 7.5, 3.0, z - 7.5, 15.0, 1.8, 15.0], p.cap);
}

/// The glass between the office and the rooms, open at the corridor.
fn glass(m: &mut Mason, p: &Paint) {
    let post = mix(p.rail, 0, 0.3);
    for (z, deep) in [(0.0, 62.0), (LOWER, DEPTH - LOWER)] {
        m.b([-4.0, 0.0, z, 2.4, 9.0, deep], mix(p.rail, 0, 0.15));
        m.b([-4.4, 9.0, z, 3.2, 1.0, deep], p.cap);
        m.b([-3.8, 37.0, z, 2.0, 1.4, deep], p.cap);
        for i in steps(4) {
            let along = z + i * (deep - 1.2) / 3.0;
            m.b([-3.6, 10.0, along, 1.6, 27.0, 1.2], post);
        }
        m.clear([-3.0, 10.0, z, 0.6, 27.0, deep], 0xcf_e9f5, 0.1);
    }
    m.b([-3.8, 37.0, 62.0, 2.0, 1.4, 24.0], p.cap);
}

/// The outer wall behind the desk, with its big window.
pub fn end(m: &mut Mason, style: &dyn Style, day: bool) {
    let p = paint(style);
    let wall = -OFFICE - 3.0;
    style.outer(m, wall, (p.wall, p.wall), -1.0);
    m.b([wall, 0.0, 62.0, 3.0, 40.0, 24.0], p.wall);
    m.b([wall - 0.2, 40.0, 61.6, 3.4, 1.4, 24.8], p.cap);
    let x = -OFFICE - 0.1;
    m.b([x, 14.0, 47.0, 1.4, 1.4, 56.0], p.cap);
    m.b([x, 34.0, 47.0, 1.2, 1.4, 56.0], p.cap);
    for z in [47.0, 65.0, 83.6, 101.8] {
        m.b([x, 14.0, z, 1.2, 21.0, 1.2], p.cap);
    }
    let pane = if day { 0xa9_d3ec } else { 0x1b_2c4f };
    m.lit([x - 0.1, 15.4, 48.0, 0.8, 18.6, 54.0], pane);
    if day {
        m.lit([x, 15.4, 48.0, 0.9, 5.0, 54.0], 0x8d_b88a);
        return;
    }
    let stars = [
        (28.0, 53.0),
        (24.0, 60.0),
        (31.0, 72.0),
        (22.0, 79.0),
        (29.0, 90.0),
        (25.0, 97.0),
    ];
    for (up, z) in stars {
        m.lit([x, up, z, 0.9, 1.0, 1.0], 0xc9_d6f2);
    }
}

/// The front wall, the roof of this look and the lamp over the step: only for whoever is inside.
pub fn front(m: &mut Mason, style: &dyn Style, day: bool, open: bool) {
    let (p, colors) = (paint(style), style.roof_colors());
    let left = -OFFICE - 3.0;
    m.b([left, 0.0, DEPTH, OFFICE + 3.0, 40.0, 3.0], p.wall);
    m.b([left, 40.0, DEPTH - 0.4, OFFICE, 1.4, 3.8], p.cap);
    let mut roof = Mason::new(style.wood());
    roof.at([-OFFICE, 0.0, 0.0], [0.0; 3], |m| {
        style.roof(m, OFFICE - 6.0, day, open);
    });
    m.out.0.extend_from_slice(&roof.out.over(HANGS).0);
    m.glass.0.extend_from_slice(&roof.glass.0);
    m.ceil([-104.2, 33.0, STEP.1 - 0.2, 0.4, 7.0, 0.4], colors.cord);
    m.ceil([-107.0, 31.0, STEP.1 - 3.0, 6.0, 2.2, 6.0], colors.shade);
    m.lit([-106.0, 30.6, STEP.1 - 2.0, 4.0, 0.6, 4.0], colors.bulb);
}
