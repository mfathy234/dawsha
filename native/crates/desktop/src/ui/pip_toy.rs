//! The toys: a ball for Pip, a ball of yarn for Mishmish, a star, a parcel,
//! an acorn, a data cube, a paper plane, a key cap and a little planet.

use super::pip::{ellipse, white};
use super::svg_path::svg_path;
use crate::companion_prefs::Who;
use iced::widget::canvas::{Frame, LineCap, Stroke};
use iced::{Color, Vector};

const BALL: Color = Color::from_rgb8(0xff, 0x6f, 0x61);
const STAR: Color = Color::from_rgb8(0xff, 0xc9, 0x45);
const PARCEL: Color = Color::from_rgb8(0xc4, 0x93, 0x5c);
const ACORN: Color = Color::from_rgb8(0xc9, 0x8a, 0x4b);
const CAP: Color = Color::from_rgb8(0x7b, 0x50, 0x38);
const CUBE: Color = Color::from_rgb8(0x3b, 0x82, 0xf6);
const PLANE: Color = Color::from_rgb8(0xf6, 0xea, 0xd4);
const KEY: Color = Color::from_rgb8(0x4b, 0x55, 0x68);
const MINT: Color = Color::from_rgb8(0x5e, 0xea, 0xd4);
const PLANET: Color = Color::from_rgb8(0x8b, 0x7c, 0xf6);
const YARN: Color = Color::from_rgb8(0x6f, 0xb6, 0xf5);
const YARN_DARK: Color = Color::from_rgb8(0x2f, 0x72, 0xc4);

/// Draws the toy of `who` with its middle at `(x, y)` in art units, turned by `spin`.
pub(super) fn draw(frame: &mut Frame, who: Who, (x, y, spin): (f32, f32, f32), scale: f32) {
    let stroke = |color: Color, width: f32| {
        Stroke::default()
            .with_color(color)
            .with_width((width * scale).max(0.6))
            .with_line_cap(LineCap::Round)
    };
    if who == Who::Mishmish {
        // The loose end trails behind where it rolled from.
        let thread = format!(
            "M{x} {}Q{} {} {} {}",
            y + 9.0,
            x - 14.0,
            y + 15.0,
            x - 30.0,
            y + 9.0
        );
        frame.stroke(&svg_path(&thread), stroke(YARN, 2.4));
    }
    frame.with_save(|f| {
        f.translate(Vector::new(x, y));
        f.rotate(spin);
        match who {
            Who::Pip => {
                ellipse(f, (0.0, 0.0), (12.0, 12.0), BALL);
                f.stroke(&svg_path("M-10 -6Q0 2 10 -6"), stroke(white(0.9), 3.0));
                ellipse(f, (-3.5, 5.0), (2.6, 2.6), white(0.6));
            }
            Who::Nilo => {
                let star = "M0 -13L4 -4L13 -4L6 2L9 12L0 6L-9 12L-6 2L-13 -4L-4 -4Z";
                f.fill(&svg_path(star), STAR);
                ellipse(f, (-2.0, -2.0), (2.6, 2.6), white(0.6));
            }
            Who::Pim => {
                f.fill(&svg_path("M-11 -10H11V10H-11Z"), PARCEL);
                f.stroke(&svg_path("M0 -10V10M-11 0H11"), stroke(white(0.8), 2.4));
            }
            Who::Fen => {
                ellipse(f, (0.0, 2.0), (9.0, 11.0), ACORN);
                f.fill(&svg_path("M-11 -1Q-10 -12 0 -12Q10 -12 11 -1Z"), CAP);
                f.stroke(&svg_path("M0 -12v-4"), stroke(CAP, 2.4));
            }
            Who::Dot => {
                f.fill(&svg_path("M-10 -10H10V10H-10Z"), CUBE);
                f.stroke(&svg_path("M-4 -4H4V4H-4Z"), stroke(white(0.9), 2.0));
            }
            Who::Quill => {
                f.fill(&svg_path("M-13 -6L14 -1L-9 11L-6 2Z"), PLANE);
                f.stroke(&svg_path("M-6 2L14 -1"), stroke(CAP, 1.8));
            }
            Who::Bit => {
                f.fill(
                    &svg_path(
                        "M-11 -7Q-11 -11 -7 -11H7Q11 -11 11 -7V7Q11 11 7 11H-7Q-11 11 -11 7Z",
                    ),
                    KEY,
                );
                f.stroke(&svg_path("M-5 -5L0 0L-5 5M2 5H7"), stroke(MINT, 2.4));
            }
            Who::Nova => {
                ellipse(f, (0.0, 0.0), (10.0, 10.0), PLANET);
                f.stroke(&svg_path("M-15 4Q0 8 15 -5"), stroke(STAR, 2.6));
                ellipse(f, (-3.0, -4.0), (3.0, 3.0), white(0.5));
            }
            Who::Mishmish => {
                ellipse(f, (0.0, 0.0), (12.0, 12.0), YARN);
                let wound = "M-11 -3Q0 -10 9 -8M-11 4Q2 -4 11 0M-7 10Q2 2 10 7M-4 -11Q6 0 3 11";
                f.stroke(&svg_path(wound), stroke(YARN_DARK, 1.8));
            }
        }
    });
}
