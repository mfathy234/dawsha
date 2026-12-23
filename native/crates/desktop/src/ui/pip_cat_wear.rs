//! The accessories fitted to Mishmish's head: the same pieces as Pip's, moved between and beside the pointed ears.

use super::pip_wear::{self, Colors};
use super::svg_path::svg_path;
use crate::companion_prefs::Accessory;
use iced::widget::canvas::{Frame, LineCap, Stroke};
use iced::{Color, Vector};

/// Where a piece drawn for Pip goes on the cat: the point it shrinks about, its size, and how far it then moves.
fn fit(accessory: Accessory) -> ((f32, f32), f32, (f32, f32)) {
    match accessory {
        Accessory::None | Accessory::Headphones => ((64.0, 64.0), 1.0, (0.0, 0.0)),
        // At the foot of the left ear.
        Accessory::Bow => ((32.0, 39.0), 0.95, (2.0, 2.0)),
        // Full size, lower for the cat's lower crown.
        Accessory::Cap => ((64.0, 36.0), 1.0, (0.0, 8.0)),
        Accessory::Glasses => ((64.0, 64.0), 1.0, (0.0, 2.0)),
        Accessory::Scarf => ((64.0, 96.0), 0.94, (0.0, 1.0)),
        Accessory::PartyHat => ((64.0, 36.0), 1.08, (0.0, 8.0)),
        Accessory::Crown => ((64.0, 31.0), 1.2, (0.0, 8.0)),
        Accessory::Flower => ((92.0, 33.0), 1.0, (1.0, 5.0)),
        Accessory::BowTie => ((64.0, 101.0), 1.0, (0.0, 0.0)),
    }
}

/// Whether the piece sits between the ears, so they stand in front of it.
pub(super) fn is_hat(accessory: Accessory) -> bool {
    matches!(
        accessory,
        Accessory::Cap | Accessory::Crown | Accessory::PartyHat
    )
}

pub(super) fn draw(frame: &mut Frame, accessory: Accessory, wear: Colors, scale: f32) {
    if accessory == Accessory::Headphones {
        headphones(frame, wear, scale);
        return;
    }
    let (about, size, moved) = fit(accessory);
    frame.with_save(|f| {
        f.translate(Vector::new(about.0 + moved.0, about.1 + moved.1));
        f.scale(size);
        f.translate(Vector::new(-about.0, -about.1));
        pip_wear::draw(f, accessory, wear, scale * size);
    });
}

/// The band runs over the forehead, so both ears stand up behind it.
fn headphones(frame: &mut Frame, wear: Colors, scale: f32) {
    let stroke = |color: Color, width: f32| {
        Stroke::default()
            .with_color(color)
            .with_width(width * scale)
            .with_line_cap(LineCap::Round)
    };
    frame.stroke(
        &svg_path("M18 66C18 22 110 22 110 66"),
        stroke(wear.worn, 4.0),
    );
    let cups =
        "M17 61Q11 61 11 68V79Q11 86 19 86H24V61ZM104 61H111Q117 61 117 68V79Q117 86 109 86H104Z";
    frame.fill(&svg_path(cups), wear.worn);
    frame.stroke(
        &svg_path("M17.5 67v13M110.5 67v13"),
        stroke(wear.detail, 2.2),
    );
}
