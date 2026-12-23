//! The toys: a ball for Pip and a ball of yarn for Mishmish.

use super::pip::{ellipse, white};
use super::svg_path::svg_path;
use crate::companion_prefs::Who;
use iced::widget::canvas::{Frame, LineCap, Stroke};
use iced::{Color, Vector};

const BALL: Color = Color::from_rgb8(0xff, 0x6f, 0x61);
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
            Who::Mishmish => {
                ellipse(f, (0.0, 0.0), (12.0, 12.0), YARN);
                let wound = "M-11 -3Q0 -10 9 -8M-11 4Q2 -4 11 0M-7 10Q2 2 10 7M-4 -11Q6 0 3 11";
                f.stroke(&svg_path(wound), stroke(YARN_DARK, 1.8));
            }
        }
    });
}
