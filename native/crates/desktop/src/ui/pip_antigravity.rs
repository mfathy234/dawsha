//! Antigravity, a rainbow arch that floats over a small bar of shadow.

use super::pip_person::Stance;
use super::pip_pixel::{blend, Anchor, Arms, Grid, Shot};
use super::pip_wear::hex;
use crate::companion_prefs::Coat;
use iced::Color;

/// Each row of the arch: its first column and how wide it is.
const ARCH: [(i32, i32); 11] = [
    (9, 4),
    (8, 6),
    (8, 6),
    (7, 8),
    (7, 8),
    (6, 10),
    (6, 10),
    (5, 12),
    (5, 12),
    (4, 14),
    (4, 14),
];

/// The colours of one coat: across the crown and across the legs, whose first also paints the feet and arms.
struct Rainbow {
    crown: [Color; 2],
    legs: [Color; 4],
}

fn rainbow(coat: Coat) -> Rainbow {
    let (crown, legs): ([u32; 2], [u32; 4]) = match coat {
        Coat::Sunset => (
            [0xfbbf24, 0xf43f5e],
            [0x8b5cf6, 0xec4899, 0xfb7185, 0x8b5cf6],
        ),
        Coat::Glacier => (
            [0x7dd3fc, 0x818cf8],
            [0x2563eb, 0x06b6d4, 0x6366f1, 0x2563eb],
        ),
        _ => (
            [0xfbbc04, 0xea4335],
            [0x4285f4, 0x34a853, 0x7878e6, 0x4285f4],
        ),
    };
    Rainbow {
        crown: crown.map(hex),
        legs: legs.map(hex),
    }
}

pub(super) fn draw(grid: &mut Grid, shot: &Shot) -> Anchor {
    let asleep = shot.stance == Stance::Sleep;
    let y = match shot.stance {
        Stance::Sleep => 7,
        Stance::Work => 2,
        _ => 2 - shot.rise - i32::from(shot.bob),
    };
    let rainbow = rainbow(shot.coat);
    arch(grid, &rainbow, y);
    let side = rainbow.legs[0];
    if !asleep {
        grid.rect((3, y + 11, 3, 1), side);
        grid.rect((16, y + 11, 3, 1), side);
        let row = if shot.stance == Stance::Cheer && shot.rise == 2 {
            18
        } else {
            17
        };
        grid.rect((7, row, 8, 1), hex(0x3c425a));
    }
    arms(grid, shot, y, side);
    // Worried eyes sit a cell lower, so a row parts them from the brows.
    let worried = shot.stance == Stance::Worried;
    let eyes = [8 + shot.look, 13 + shot.look];
    grid.eyes(eyes, y + 4 + i32::from(worried), shot.eyes, Color::WHITE);
    if worried {
        grid.brows([8, 13], y + 3, Color::WHITE);
    }
    if shot.yawning {
        grid.rect((10, y + 6, 2, 1), Color::WHITE);
    }
    Anchor {
        brim: y,
        top: y,
        left: 7,
        right: 15,
        eyes: [8, 13],
        eye_row: y + 4,
        chin: y + 6,
    }
}

/// The crown's colours turn into the legs' on the way down; the last rows open into the arch.
fn arch(grid: &mut Grid, rainbow: &Rainbow, y: i32) {
    for (row, (x, width)) in (0..).zip(ARCH) {
        let mix = ((row - 1) as f32 / 6.0).clamp(0.0, 1.0);
        for col in x..x + width {
            if row >= 8 && col > 17 - row && col < row + 4 {
                continue;
            }
            let crown = blend(&rainbow.crown, (col - 7) as f32 / 7.0);
            let legs = blend(&rainbow.legs, (col - 4) as f32 / 13.0);
            grid.dot(col, y + row, blend(&[crown, legs], mix));
        }
    }
}

fn arms(grid: &mut Grid, shot: &Shot, y: i32, color: Color) {
    match shot.arms {
        Arms::Up => {
            grid.rect((4, y + 3, 2, 1), color);
            grid.rect((3, y + 1, 1, 2), color);
            grid.rect((16, y + 3, 2, 1), color);
            grid.rect((18, y + 1, 1, 2), color);
        }
        Arms::Wave(swing) => {
            grid.rect((16, y + 5, 2, 1), color);
            grid.rect((18 + swing, y + 3, 1, 2), color);
        }
        Arms::Side(..) => {}
    }
}
