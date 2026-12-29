//! The faces two companions make at each other, drawn over the ones they have: eyes, brows, mouth, blush and flower.
//! Places are given in the art of whoever wears them; `size` is against the puppy's face, `px` a pixel's art units.

use super::pip::{ellipse, turned};
use super::pip_wear::hex;
use super::svg_path::svg_path;
use crate::gesture::{Gaze, Lips, Mien};
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Vector};
use std::f32::consts::TAU;

const PETAL: Color = hex(0xffd3e2);
const PISTIL: Color = hex(0xf4b73f);

/// Where a face is drawn and with which ink.
#[derive(Clone, Copy)]
pub(super) struct Pen {
    pub ink: Color,
    pub px: f32,
    /// Against the puppy's face.
    pub size: f32,
}

impl Pen {
    fn line(self, frame: &mut Frame, at: (f32, f32), d: &str, width: f32) {
        self.stroke(frame, at, &svg_path(d), width);
    }

    fn stroke(self, frame: &mut Frame, at: (f32, f32), path: &Path, width: f32) {
        let stroke = Stroke::default()
            .with_color(self.ink)
            .with_width((width * self.px * self.size).max(0.9))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        frame.with_save(|f| {
            f.translate(Vector::new(at.0, at.1));
            f.scale(self.size);
            f.stroke(path, stroke);
        });
    }
}

/// Draws eyes that are not open, about the two `centres`. False when they are, for the wearer to draw its own.
pub(super) fn eyes(frame: &mut Frame, pen: Pen, mien: Mien, centres: [(f32, f32); 2]) -> bool {
    for (at, side) in centres.into_iter().zip([-1.0, 1.0]) {
        match mien.gaze {
            Gaze::Open | Gaze::Wide | Gaze::Cross => return false,
            Gaze::Happy => pen.line(frame, at, "M-10 3q10 -11 20 0", 3.4),
            Gaze::Shut => pen.line(frame, at, "M-10 0q10 9 20 0", 3.2),
            Gaze::Dizzy => pen.stroke(frame, at, &spiral(mien.spin * side), 2.6),
        }
    }
    true
}

fn spiral(turn: f32) -> Path {
    Path::new(|path| {
        path.move_to(Point::ORIGIN);
        for step in 1..46 {
            let along = step as f32 * 0.3;
            let (sin, cos) = (along + turn).sin_cos();
            path.line_to(Point::new(along * 0.75 * cos, along * 0.75 * sin));
        }
    })
}

/// Over open eyes that are cross: lids of the colour `skin` that fall toward the middle, each with a brow on it.
/// `look` is how far the eyes under them are turned.
pub(super) fn brows(
    frame: &mut Frame,
    pen: Pen,
    mien: Mien,
    skin: Color,
    look: (f32, f32),
    centres: [(f32, f32); 2],
) {
    if mien.gaze != Gaze::Cross {
        return;
    }
    let look = (look.0 / pen.size, look.1 / pen.size);
    for (at, side) in centres.into_iter().zip([-1.0_f32, 1.0]) {
        let brow = |x: f32| -12.5 + 8.0 * (15.0 - side * x) / 28.0;
        frame.with_save(|f| {
            f.translate(Vector::new(at.0, at.1));
            f.scale(pen.size);
            f.fill(&under(look, brow), skin);
        });
        let line = Path::line(
            Point::new(side * 13.0, brow(side * 13.0)),
            Point::new(side * -12.0, brow(side * -12.0)),
        );
        pen.stroke(frame, at, &line, 3.6);
    }
}

/// The part of an eye above `brow`, so the lid never reaches past the eye.
fn under(look: (f32, f32), brow: impl Fn(f32) -> f32) -> Path {
    const EYE: (f32, f32) = (12.2, 13.2);
    const STEPS: i32 = 16;
    let column = |step: i32| {
        let share = step as f32 / STEPS as f32 * 2.0 - 1.0;
        let x = look.0 + EYE.0 * share;
        let half = EYE.1 * (1.0 - share * share).max(0.0).sqrt();
        let top = look.1 - half;
        (x, top, brow(x).clamp(top, look.1 + half))
    };
    Path::new(|path| {
        let (x, top, _) = column(0);
        path.move_to(Point::new(x, top));
        for step in 1..=STEPS {
            let (x, top, _) = column(step);
            path.line_to(Point::new(x, top));
        }
        for step in (0..=STEPS).rev() {
            let (x, _, low) = column(step);
            path.line_to(Point::new(x, low));
        }
        path.close();
    })
}

/// Draws the mouth under `at`, the lower end of the nose. False for a smile, which each has of its own.
pub(super) fn lips(frame: &mut Frame, pen: Pen, mien: Mien, tongue: Color, at: (f32, f32)) -> bool {
    match mien.lips {
        Lips::Smile => return false,
        Lips::Flat => pen.line(frame, at, "M-6 7h12", 2.4),
        Lips::Frown => pen.line(frame, at, "M-8 9q8 -7 16 0", 2.6),
        Lips::Wavy => pen.line(frame, at, "M-10 7q3.3 -4 6.6 0t6.6 0t6.6 0", 2.4),
        Lips::Shout => {
            let size = pen.size;
            let open = (at.0, at.1 + 8.0 * size);
            ellipse(frame, open, (6.5 * size, 7.5 * size), pen.ink);
            let low = (at.0, at.1 + 11.5 * size);
            ellipse(frame, low, (4.0 * size, 3.0 * size), tongue);
        }
    }
    true
}

/// How much wider and taller the cheeks are.
pub(super) fn blush(mien: Option<Mien>) -> (f32, f32) {
    let warm = mien.map_or(0.0, |mien| mien.blush);
    (2.0 * warm, 1.5 * warm)
}

/// The flower in its hair, when it was given one.
pub(super) fn worn_flower(frame: &mut Frame, mien: Option<Mien>, at: (f32, f32)) {
    if let Some(mien) = mien.filter(|mien| mien.flower > 0.01) {
        flower(frame, at, 1.25 * mien.flower);
    }
}

pub(super) fn flower(frame: &mut Frame, at: (f32, f32), size: f32) {
    for petal in 0..5 {
        turned(frame, at, petal as f32 / 5.0 * TAU, |f| {
            let radius = 4.6 * size;
            ellipse(f, (at.0 + 6.0 * size, at.1), (radius, radius), PETAL);
        });
    }
    ellipse(frame, at, (3.6 * size, 3.6 * size), PISTIL);
}
