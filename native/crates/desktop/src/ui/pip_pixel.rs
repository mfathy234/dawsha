//! The pixel mascots: what a moment looks like in whole cells, and the one painter their grids, accessories and toys
//! go through. Cell edges, not widths, are rounded, so neighbours share an edge and no seam shows between them.

use super::pip::Pip;
use super::pip_person::{snores, stance, Stance};
use super::pip_wear::{colors, hex, Colors};
use super::{pip_antigravity, pip_claude, pip_codex, pip_mien};
use crate::companion::Mood;
use crate::companion_prefs::{Accessory, Coat, Who};
use crate::gesture::{Gaze, Lips, Mien};
use iced::widget::canvas::Frame;
use iced::{Color, Point, Size};

pub(crate) const COLS: usize = 22;
pub(crate) const ROWS: usize = 20;
/// One cell in art units.
const CELL: f32 = 6.6;
/// The art's middle across and the line the mascots stand on.
const MIDDLE: f32 = 64.0;
const GROUND: f32 = 121.0;
/// The row whose top is the ground.
const GROUND_ROW: f32 = 18.0;
/// The lift, in art units, that raises a mascot by one more cell.
const HOP_STEP: f32 = 8.0;

/// The cells of one picture, row by row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grid(pub(crate) [[Option<Color>; COLS]; ROWS]);

impl Grid {
    fn new() -> Self {
        Self([[None; COLS]; ROWS])
    }

    pub(super) fn rect(&mut self, (x, y, w, h): (i32, i32, i32, i32), color: Color) {
        for row in y.max(0)..(y + h).min(ROWS as i32) {
            for col in x.max(0)..(x + w).min(COLS as i32) {
                self.0[row as usize][col as usize] = Some(color);
            }
        }
    }

    pub(super) fn dot(&mut self, x: i32, y: i32, color: Color) {
        self.rect((x, y, 1, 1), color);
    }

    /// A pair of eyes whose open form is two cells tall from `y`.
    pub(super) fn eyes(&mut self, xs: [i32; 2], y: i32, eyes: Eyes, color: Color) {
        for x in xs {
            match eyes {
                Eyes::Open => self.rect((x, y, 1, 2), color),
                Eyes::Half => self.dot(x, y + 1, color),
                Eyes::Shut => self.rect((x, y + 1, 2, 1), color),
                Eyes::Happy => {
                    self.dot(x, y, color);
                    self.dot(x - 1, y + 1, color);
                    self.dot(x + 1, y + 1, color);
                }
            }
        }
    }

    /// Brows that rise toward the middle, ending at the columns `inner`.
    pub(super) fn brows(&mut self, [left, right]: [i32; 2], y: i32, color: Color) {
        self.dot(left - 1, y, color);
        self.dot(left, y - 1, color);
        self.dot(right, y - 1, color);
        self.dot(right + 1, y, color);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Eyes {
    Open,
    Half,
    Shut,
    Happy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Arms {
    /// At the sides, each raised a cell or not: typing, or batting a toy.
    Side(bool, bool),
    Up,
    /// The right arm up, its hand swung by this many cells.
    Wave(i32),
}

/// One moment of a mascot, in whole cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Shot {
    pub stance: Stance,
    pub coat: Coat,
    pub eyes: Eyes,
    pub arms: Arms,
    /// Which feet are off the ground while they shuffle.
    pub step: Option<bool>,
    /// The cells a hop has raised it.
    pub rise: i32,
    /// Whether it floats a cell higher.
    pub bob: bool,
    pub cursor: bool,
    /// The eyes turned a cell left or right.
    pub look: i32,
    pub yawning: bool,
}

/// Where a mascot takes its accessories.
#[derive(Debug, Clone, Copy)]
pub(super) struct Anchor {
    /// The first row of a bow or flower.
    pub brim: i32,
    pub top: i32,
    pub left: i32,
    pub right: i32,
    pub eyes: [i32; 2],
    pub eye_row: i32,
    pub chin: i32,
}

pub(super) fn is_pixel(who: Who) -> bool {
    matches!(who, Who::Claude | Who::Codex | Who::Antigravity)
}

fn shot(pip: &Pip, asleep: bool) -> Shot {
    let pose = pip.pose;
    let stance = stance(pip, asleep);
    let lift = pip.lift + pose.lift;
    let moving = matches!(pip.mood, Mood::Working | Mood::Waiting) && pip.breath != 0.0;
    let step = moving.then(|| pip.breath.abs() > 0.75);
    let eyes = if let Some(mien) = pose.mien.filter(|_| stance != Stance::Sleep) {
        eyes_in(mien, pose.lids)
    } else if stance == Stance::Sleep || pose.lids >= 0.6 || pose.yawn > 0.2 {
        Eyes::Shut
    } else if stance == Stance::Cheer {
        Eyes::Happy
    } else if pose.lids >= 0.3 {
        Eyes::Half
    } else {
        Eyes::Open
    };
    let arms = if stance == Stance::Cheer || pose.squash.1 < 0.95 {
        Arms::Up
    } else if pose.wave > 0.5 {
        Arms::Wave(i32::from(pose.tail > 0.1))
    } else if let (Stance::Work, Some(step)) = (stance, step) {
        Arms::Side(step, !step)
    } else {
        Arms::Side(pose.paws.0 > 3.0, pose.paws.1 > 3.0)
    };
    Shot {
        stance,
        coat: pip.coat,
        eyes,
        arms,
        step,
        rise: (lift / HOP_STEP).ceil().clamp(0.0, 2.0) as i32,
        bob: pip.breath > 0.0 && matches!(stance, Stance::Sit | Stance::Worried),
        cursor: stance != Stance::Work || pip.breath >= 0.0,
        look: match pip.look.0 {
            x if x > 1.5 => 1,
            x if x < -1.5 => -1,
            _ => 0,
        },
        yawning: pose.yawn > 0.2 || pose.mien.is_some_and(|mien| mien.lips == Lips::Shout),
    }
}

/// The eyes of a scene, in whole cells: dizzy ones blink out of step.
fn eyes_in(mien: Mien, lids: f32) -> Eyes {
    match mien.gaze {
        Gaze::Happy => Eyes::Happy,
        Gaze::Shut => Eyes::Shut,
        Gaze::Cross => Eyes::Half,
        Gaze::Dizzy if mien.spin.sin() > 0.0 => Eyes::Shut,
        Gaze::Dizzy => Eyes::Half,
        Gaze::Open | Gaze::Wide if lids >= 0.3 => Eyes::Half,
        Gaze::Open | Gaze::Wide => Eyes::Open,
    }
}

/// The colour `t` (0 to 1) of the way along evenly spaced `stops`.
pub(super) fn blend(stops: &[Color], t: f32) -> Color {
    let along = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let at = (along as usize).min(stops.len() - 2);
    let (from, to, part) = (stops[at], stops[at + 1], along - at as f32);
    let mix = |from: f32, to: f32| from + (to - from) * part;
    Color::from_rgb(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b))
}

fn mascot(who: Who, shot: &Shot, grid: &mut Grid) -> Anchor {
    match who {
        Who::Codex => pip_codex::draw(grid, shot),
        Who::Antigravity => pip_antigravity::draw(grid, shot),
        _ => pip_claude::draw(grid, shot),
    }
}

/// The whole picture of one moment.
fn picture(pip: &Pip, shot: &Shot) -> Grid {
    let mut grid = Grid::new();
    let anchor = mascot(pip.who, shot, &mut grid);
    if pip.accessory.fits(pip.who) {
        wear(&mut grid, pip.accessory, anchor, colors(shot.coat));
    }
    if shot.stance == Stance::Worried {
        sweat(&mut grid, anchor.top);
    }
    if pip.pose.mien.is_some_and(|mien| mien.gaze == Gaze::Cross) {
        cross_brows(&mut grid, anchor, shot.look, pip.who, colors(shot.coat).ink);
    }
    if shot.stance == Stance::Work {
        laptop(&mut grid);
    }
    grid
}

/// Brows that fall toward the middle, on the upper half of the eyes.
fn cross_brows(grid: &mut Grid, at: Anchor, look: i32, who: Who, ink: Color) {
    let (color, row) = match who {
        Who::Claude => (ink, at.eye_row),
        _ => (Color::WHITE, at.eye_row - 1),
    };
    for (x, out) in at.eyes.into_iter().zip([-1, 1]) {
        for (x, y) in [(x + look, row), (x + look + out, row - 1)] {
            // On the face only, or a cell would hang in the air beside it.
            let face = |x: i32, y: i32| {
                let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
                *grid.0.get(y)?.get(x)?
            };
            if face(x, y).is_some() {
                grid.dot(x, y, color);
            }
        }
    }
}

/// The mascot as it sits idle, for the tray.
pub(crate) fn resting(who: Who, coat: Coat) -> Grid {
    let shot = Shot {
        stance: Stance::Sit,
        coat,
        eyes: Eyes::Open,
        arms: Arms::Side(false, false),
        step: None,
        rise: 0,
        bob: false,
        cursor: true,
        look: 0,
        yawning: false,
    };
    let mut grid = Grid::new();
    mascot(who, &shot, &mut grid);
    grid
}

/// The cells a leaning mascot may move to either side.
const SWAY: usize = 4;

/// The picture leaning by `angle` from the row `root`: whole rows step aside, so every cell stays a square.
fn leaning(grid: &Grid, angle: f32, root: f32) -> [[Option<Color>; COLS + 2 * SWAY]; ROWS] {
    std::array::from_fn(|row| {
        let aside = (angle.sin() * (root - row as f32 - 0.5)).round() as i32;
        let start = (SWAY as i32 + aside).clamp(0, 2 * SWAY as i32) as usize;
        let mut line = [None; COLS + 2 * SWAY];
        line[start..start + COLS].copy_from_slice(&grid.0[row]);
        line
    })
}

/// Draws the mascot in a frame whose pixels are `scale` to the art unit, with its snores and its toy. It leans from
/// the height `root` of the art.
pub(super) fn draw(frame: &mut Frame, pip: &Pip, asleep: bool, root: f32, scale: f32) {
    let shot = shot(pip, asleep);
    // The entrance grows it evenly; other stretches would bend the squares.
    let (wide, tall) = pip.pose.squash;
    let grow = if wide == tall { wide } else { 1.0 };
    let cell = CELL * grow * scale;
    let origin = Point::new(
        MIDDLE * scale - cell * COLS as f32 / 2.0,
        GROUND * scale - cell * GROUND_ROW,
    );
    let root = GROUND_ROW + (root - GROUND) / CELL;
    let grid = leaning(&picture(pip, &shot), pip.pose.lean, root);
    let origin = Point::new(origin.x - SWAY as f32 * cell, origin.y);
    paint(frame, &grid, origin, cell);
    if pip.pose.mien.is_some() {
        // On the first filled cell of a column right of the middle.
        const COLUMN: usize = SWAY + 14;
        let top = grid.iter().position(|row| row[COLUMN].is_some());
        let x = (origin.x + (COLUMN as f32 + 0.5) * cell) / scale;
        let y = (origin.y + top.unwrap_or(0) as f32 * cell) / scale;
        frame.with_save(|f| {
            f.scale(scale);
            pip_mien::worn_flower(f, pip.pose.mien, (x, y));
        });
    }
    if shot.stance == Stance::Sleep {
        frame.with_save(|f| {
            f.scale(scale);
            snores(f, scale);
        });
    }
    if let Some((x, y, _)) = pip.pose.toy {
        let toy = toy(pip.who);
        let col = ((x * scale - origin.x) / cell - toy[0].len() as f32 / 2.0).round();
        let row = ((y * scale - origin.y) / cell - toy.len() as f32 / 2.0).round();
        let at = Point::new(origin.x + col * cell, origin.y + row * cell);
        paint(frame, &toy, at, cell);
    }
}

/// Fills the cells, equal neighbours merged into one rectangle: along the row, then down while the rows below hold
/// the same run.
fn paint<const W: usize>(frame: &mut Frame, rows: &[[Option<Color>; W]], origin: Point, cell: f32) {
    let edge = |from: f32, at: usize| ((from + at as f32 * cell) * 4.0).round() / 4.0;
    let mut done = vec![[false; W]; rows.len()];
    for y in 0..rows.len() {
        for x in 0..W {
            let Some(color) = rows[y][x].filter(|_| !done[y][x]) else {
                continue;
            };
            let same = |row: usize, col: usize, done: &[[bool; W]]| {
                !done[row][col] && rows[row][col] == Some(color)
            };
            let right = (x + 1..W).find(|&col| !same(y, col, &done)).unwrap_or(W);
            let bottom = (y + 1..rows.len())
                .find(|&row| !(x..right).all(|col| same(row, col, &done)))
                .unwrap_or(rows.len());
            for row in &mut done[y..bottom] {
                row[x..right].fill(true);
            }
            let (left, top) = (edge(origin.x, x), edge(origin.y, y));
            frame.fill_rectangle(
                Point::new(left, top),
                Size::new(edge(origin.x, right) - left, edge(origin.y, bottom) - top),
                color,
            );
        }
    }
}

fn laptop(grid: &mut Grid) {
    grid.rect((6, 13, 10, 4), hex(0xc4cad6));
    grid.rect((5, 17, 12, 1), hex(0x8c94a4));
    grid.rect((10, 14, 2, 2), hex(0xf5f7fa));
}

/// The drop beside a worried head.
fn sweat(grid: &mut Grid, top: i32) {
    let blue = hex(0x74b6ff);
    grid.dot(2, top, blue);
    grid.rect((1, top + 1, 2, 2), blue);
}

fn wear(grid: &mut Grid, accessory: Accessory, at: Anchor, wear: Colors) {
    let (worn, detail) = (wear.worn, wear.detail);
    match accessory {
        Accessory::Bow => {
            let x = at.left + 1;
            grid.rect((x, at.brim, 1, 3), worn);
            grid.rect((x + 4, at.brim, 1, 3), worn);
            grid.rect((x + 1, at.brim + 1, 3, 1), worn);
            grid.dot(x + 2, at.brim + 1, detail);
        }
        Accessory::Flower => {
            let (x, y) = (at.right - 2, at.brim + 1);
            grid.rect((x - 1, y, 3, 1), Color::WHITE);
            grid.rect((x, y - 1, 1, 3), Color::WHITE);
            grid.dot(x, y, worn);
        }
        Accessory::Glasses => glasses(grid, at, worn),
        Accessory::Headphones => {
            grid.rect((at.left, at.top - 1, at.right - at.left, 1), worn);
            for x in [at.left - 1, at.right] {
                grid.rect((x, at.top, 1, at.eye_row - at.top), worn);
            }
            for x in [at.left - 1, at.right - 1] {
                grid.rect((x, at.eye_row, 2, 3), worn);
            }
        }
        Accessory::Crown => {
            for x in [7, 10, 11, 14] {
                grid.dot(x, at.top - 2, worn);
            }
            grid.rect((7, at.top - 1, 8, 1), worn);
        }
        Accessory::BowTie => {
            for x in [8, 13] {
                grid.rect((x, at.chin, 1, 3), worn);
            }
            grid.rect((8, at.chin + 1, 6, 1), worn);
            grid.rect((10, at.chin + 1, 2, 1), detail);
        }
        Accessory::None | Accessory::Cap | Accessory::Scarf | Accessory::PartyHat => {}
    }
}

/// A frame round each eye and the bridge between them.
fn glasses(grid: &mut Grid, at: Anchor, worn: Color) {
    let y = at.eye_row;
    for x in at.eyes {
        grid.rect((x - 2, y - 1, 5, 1), worn);
        grid.rect((x - 2, y + 2, 5, 1), worn);
        grid.rect((x - 2, y, 1, 2), worn);
        grid.rect((x + 2, y, 1, 2), worn);
    }
    let [left, right] = at.eyes;
    grid.rect((left + 3, y, right - left - 5, 1), worn);
}

/// A mug, a rubber duck or a balloon.
fn toy(who: Who) -> [[Option<Color>; 5]; 5] {
    let (art, main, other) = match who {
        Who::Codex => (
            [".##..", ".#o++", "#.#..", "####.", ".###."],
            0xfbbf24,
            0xf97316,
        ),
        Who::Antigravity => (
            [".##..", "#o##.", "####.", ".##..", "..+.."],
            0xf06292,
            0x8c94a4,
        ),
        _ => (
            ["+.+..", "####.", "#oo##", "####.", ".##.."],
            0xc4cad6,
            0x8c94a4,
        ),
    };
    art.map(|line| {
        std::array::from_fn(|at| match line.as_bytes()[at] {
            b'#' => Some(hex(main)),
            b'+' => Some(hex(other)),
            b'o' => Some(if who == Who::Codex {
                hex(0x1d1610)
            } else {
                Color::WHITE
            }),
            _ => None,
        })
    })
}
