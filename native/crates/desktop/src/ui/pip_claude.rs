//! Claude, a terracotta block on four legs, with side arms and upright dark eyes.

use super::pip_person::Stance;
use super::pip_pixel::{Anchor, Arms, Grid, Shot};
use super::pip_wear::colors;
use iced::Color;

pub(super) fn draw(grid: &mut Grid, shot: &Shot) -> Anchor {
    let wear = colors(shot.coat);
    let (body, ink) = (wear.body, wear.ink);
    let y = match shot.stance {
        Stance::Sleep => 10,
        Stance::Work => 5,
        _ => 8 - shot.rise,
    };
    grid.rect((5, y, 12, 8), body);
    limbs(grid, shot, y, body);
    let eyes = [7 + shot.look, 14 + shot.look];
    // Worried eyes sit a cell lower, so a row parts them from the brows.
    let worried = shot.stance == Stance::Worried;
    grid.eyes(eyes, y + 2 + i32::from(worried), shot.eyes, ink);
    if worried {
        grid.brows([8, 13], y + 1, ink);
    }
    if shot.yawning {
        grid.rect((10, y + 5, 2, 2), ink);
    }
    Anchor {
        brim: y - 1,
        top: y,
        left: 5,
        right: 17,
        eyes: [7, 14],
        eye_row: y + 2,
        chin: y + 5,
    }
}

fn limbs(grid: &mut Grid, shot: &Shot, y: i32, body: Color) {
    match shot.arms {
        Arms::Up => {
            for (x, row) in [(3, y + 1), (17, y + 1), (2, y - 1), (18, y - 1)] {
                grid.rect((x, row, 2, 2), body);
            }
        }
        Arms::Wave(swing) => {
            for (x, row) in [(3, y + 4), (17, y + 2), (18 + swing, y)] {
                grid.rect((x, row, 2, 2), body);
            }
        }
        Arms::Side(left, right) => {
            grid.rect((3, y + 4 - i32::from(left), 2, 2), body);
            grid.rect((17, y + 4 - i32::from(right), 2, 2), body);
        }
    }
    if shot.stance != Stance::Sleep {
        for (at, x) in [6, 8, 13, 15].into_iter().enumerate() {
            let lifted = shot.step.is_some_and(|step| (at % 2 == 0) == step);
            grid.rect((x, y + 8, 1, if lifted { 1 } else { 2 }), body);
        }
    }
}
