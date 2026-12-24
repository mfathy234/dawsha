//! Codex, a blue-violet cloud whose face is a `>_` prompt; the `_` blinks like a cursor while it works.

use super::pip_person::Stance;
use super::pip_pixel::{blend, Anchor, Arms, Eyes, Grid, Shot};
use super::pip_wear::hex;
use crate::companion_prefs::Coat;
use iced::Color;

/// Each row of the cloud: its first column and how wide it is.
const CLOUD: [(i32, i32); 9] = [
    (8, 4),
    (6, 10),
    (5, 12),
    (4, 14),
    (4, 14),
    (4, 14),
    (5, 12),
    (5, 12),
    (6, 10),
];

/// The colour `t` (0 to 1) of the way down the cloud.
fn shade(coat: Coat, t: f32) -> Color {
    let stops: [u32; 3] = match coat {
        Coat::Lagoon => [0x8fdccf, 0x3fbdbd, 0x137a99],
        Coat::Orchid => [0xe9aaf0, 0xc47ae6, 0x8636c8],
        _ => [0xb1a7ff, 0x7a9dff, 0x3941ff],
    };
    blend(&stops.map(hex), t)
}

pub(super) fn draw(grid: &mut Grid, shot: &Shot) -> Anchor {
    let asleep = shot.stance == Stance::Sleep;
    let y = match shot.stance {
        Stance::Sleep => 9,
        Stance::Work => 4,
        _ => 7 - shot.rise,
    };
    for (row, (x, width)) in (0..).zip(CLOUD) {
        grid.rect((x, y + row, width, 1), shade(shot.coat, row as f32 / 8.0));
    }
    grid.rect((13, y, 2, 1), shade(shot.coat, 0.0));
    face(grid, shot, y);
    if !asleep {
        let feet = shade(shot.coat, 1.0);
        for (at, x) in [8, 12].into_iter().enumerate() {
            let lifted = shot.step.is_some_and(|step| (at == 0) == step);
            grid.rect((x, y + 9, 2, if lifted { 1 } else { 2 }), feet);
        }
        arms(grid, shot, y);
    }
    Anchor {
        brim: y - 1,
        top: y,
        left: 5,
        right: 17,
        eyes: [8, 13],
        eye_row: y + 3,
        chin: y + 6,
    }
}

fn face(grid: &mut Grid, shot: &Shot, y: i32) {
    let white = Color::WHITE;
    if shot.stance == Stance::Sleep {
        grid.rect((7, y + 5, 3, 1), white);
        grid.rect((12, y + 5, 3, 1), white);
        return;
    }
    if shot.eyes == Eyes::Happy {
        for x in [7, 12] {
            grid.dot(x, y + 4, white);
            grid.dot(x + 1, y + 3, white);
            grid.dot(x + 2, y + 4, white);
        }
        return;
    }
    // A worried face sits a cell lower, to leave the brows on the cloud.
    let worried = shot.stance == Stance::Worried;
    let y = y + i32::from(worried);
    let x = 7 + shot.look;
    if shot.eyes == Eyes::Shut {
        grid.rect((x, y + 4, 2, 1), white);
    } else {
        grid.dot(x, y + 3, white);
        grid.dot(x + 1, y + 4, white);
        grid.dot(x, y + 5, white);
    }
    if shot.cursor {
        grid.rect((x + 4, y + 5, 4, 1), white);
    }
    if worried {
        grid.brows([8, 13], y + 1, white);
    }
}

fn arms(grid: &mut Grid, shot: &Shot, y: i32) {
    let color = shade(shot.coat, 0.55);
    match shot.arms {
        Arms::Up => {
            grid.rect((2, y + 1, 2, 2), color);
            grid.rect((18, y + 1, 2, 2), color);
        }
        Arms::Wave(swing) => {
            grid.rect((3, y + 5, 1, 2), color);
            grid.rect((18, y + 3, 1, 2), color);
            grid.rect((19 + swing, y + 1, 1, 2), color);
        }
        Arms::Side(left, right) => {
            grid.rect((3, y + 5 - i32::from(left), 1, 2), color);
            grid.rect((18, y + 5 - i32::from(right), 1, 2), color);
        }
    }
}
