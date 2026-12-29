//! Dot, a little helper bot: a screen for a face, an antenna, ears, arms and a core that glows. Its art is drawn
//! twice the size of its first one, so it shares the others' ground.

use super::pip::{ellipse, fill_path, turned, white, Pip};
use super::pip_mien::{self, Pen};
use super::pip_person::{block, line, snores};
use super::pip_wear::{self, hex, Colors};
use crate::companion::Mood;
use iced::widget::canvas::Frame;
use iced::{Color, Vector};

/// Its eyes, and their size against the puppy's.
const EYES: [(f32, f32); 2] = [(53.0, 45.6), (75.0, 45.6)];
const SCREEN: f32 = 0.55;
const SHELL: u32 = 0xf8fafc;
const OUTLINE: u32 = 0xcbd5e1;
/// How far an arm turns about its shoulder to point up.
const ARM_UP: f32 = 115.0 * std::f32::consts::PI / 180.0;
/// How far the antenna falls when nothing is well.
const DROOP: f32 = -35.0 * std::f32::consts::PI / 180.0;

/// What Dot's screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Face {
    Rest,
    Think,
    Greet,
    Cheer,
    Sleep,
}

fn face_of(pip: &Pip, asleep: bool) -> Face {
    if asleep {
        Face::Sleep
    } else if pip.pose.mien.is_some() {
        Face::Rest
    } else if pip.pose.wave > 0.0 || pip.mood == Mood::Waiting {
        Face::Greet
    } else if pip.lift > 0.0 || pip.pose.lift > 6.0 {
        Face::Cheer
    } else if pip.mood == Mood::Working && pip.pose.toy.is_none() {
        Face::Think
    } else {
        Face::Rest
    }
}

pub(super) fn draw(frame: &mut Frame, pip: Pip, asleep: bool, wear: Colors, px: f32) {
    let face = face_of(&pip, asleep);
    let (brand, screen, eye) = (wear.body, wear.ink, wear.shade);
    frame.translate(Vector::new(64.0, 122.0));
    frame.scale(super::pip_person::ROOM);
    frame.translate(Vector::new(-64.0, -122.0));
    if face == Face::Sleep {
        // Settled a little on the ground.
        frame.translate(Vector::new(64.0, 122.0));
        frame.scale_nonuniform(Vector::new(1.03, 0.94));
        frame.translate(Vector::new(-64.0, -122.0));
    }
    arm(frame, &pip, face, true, brand, px);
    arm(frame, &pip, face, false, brand, px);
    block(frame, (49.0, 112.0), (10.0, 10.0), 4.0, hex(OUTLINE));
    block(frame, (69.0, 112.0), (10.0, 10.0), 4.0, hex(OUTLINE));
    block(frame, (57.0, 74.0), (14.0, 8.0), 3.0, hex(OUTLINE));
    block(frame, (42.0, 80.0), (44.0, 35.0), 14.0, brand);
    let glow = if face == Face::Sleep { 0.35 } else { 1.0 };
    ellipse(frame, (64.0, 97.0), (5.2, 5.2), Color { a: glow, ..eye });
    frame.with_save(|f| {
        f.translate(Vector::new(pip.pose.nod.0, pip.pose.nod.1));
        let droop = if face == Face::Sleep { DROOP } else { 0.0 };
        turned(f, (64.0, 22.0), droop, |f| {
            line(f, "M64 22V11", 3.2, hex(OUTLINE), px);
            ellipse(f, (64.0, 9.0), (4.8, 4.8), Color { a: glow, ..brand });
        });
        block(f, (21.0, 38.0), (9.0, 18.0), 4.0, brand);
        block(f, (98.0, 38.0), (9.0, 18.0), 4.0, brand);
        block(f, (25.8, 18.8), (76.4, 58.4), 25.0, hex(OUTLINE));
        block(f, (28.2, 21.2), (71.6, 53.6), 23.0, hex(SHELL));
        block(f, (36.0, 29.0), (56.0, 38.0), 17.0, screen);
        let cheek = Color {
            a: if face == Face::Cheer { 0.85 } else { 0.45 },
            ..wear.cheek
        };
        let warm = pip_mien::blush(pip.pose.mien).0 * 0.6;
        ellipse(f, (43.6, 58.0), (3.4 + warm, 3.4), cheek);
        ellipse(f, (84.4, 58.0), (3.4 + warm, 3.4), cheek);
        let pen = Pen {
            ink: eye,
            px,
            size: SCREEN,
        };
        let mien = pip.pose.mien;
        if !mien.is_some_and(|mien| pip_mien::eyes(f, pen, mien, EYES)) {
            eyes(f, &pip, face, eye, px);
        }
        if let Some(mien) = mien {
            pip_mien::brows(f, pen, mien, screen, pip.look, EYES);
        }
        if !mien.is_some_and(|mien| pip_mien::lips(f, pen, mien, screen, (64.0, 53.5))) {
            mouth(f, &pip, face, eye, px);
        }
        pip_mien::worn_flower(f, mien, (90.0, 22.0));
        if pip.accessory.fits(pip.who) {
            pip_wear::draw(f, pip.accessory, wear, px);
        }
    });
    match face {
        Face::Think => dots(frame, brand),
        Face::Sleep => snores(frame, px),
        Face::Rest | Face::Greet | Face::Cheer => {}
    }
}

fn arm(frame: &mut Frame, pip: &Pip, face: Face, left: bool, brand: Color, px: f32) {
    let (root, limb, hand, side) = if left {
        ((44.0, 90.0), "M44 90L35 104", (34.0, 106.0), 1.0)
    } else {
        ((84.0, 90.0), "M84 90L93 104", (94.0, 106.0), -1.0)
    };
    let paw = if left {
        pip.pose.paws.0
    } else {
        pip.pose.paws.1
    };
    let up = match face {
        Face::Cheer => 1.0,
        Face::Greet if !left && pip.pose.wave > 0.0 => pip.pose.wave - pip.pose.tail,
        Face::Greet if !left => 1.0,
        _ => paw / 16.0,
    };
    turned(frame, root, side * ARM_UP * up, |f| {
        line(f, limb, 7.2, brand, px);
        ellipse(f, hand, (5.8, 5.8), hex(OUTLINE));
        ellipse(f, hand, (4.4, 4.4), hex(SHELL));
    });
}

fn eyes(frame: &mut Frame, pip: &Pip, face: Face, eye: Color, px: f32) {
    let lids = pip.pose.lids;
    if face == Face::Sleep || lids >= 0.82 {
        line(
            frame,
            "M48 46.8Q53 51.2 58 46.8M70 46.8Q75 51.2 80 46.8",
            2.8,
            eye,
            px,
        );
        return;
    }
    let turn = if face == Face::Think {
        (1.6, -1.6)
    } else {
        pip.look
    };
    let tall = 6.8 * (1.0 - lids);
    for x in [53.0, 75.0] {
        ellipse(frame, (x + turn.0, 45.6 + turn.1), (5.6, tall), eye);
        if lids < 0.4 {
            ellipse(
                frame,
                (x + 2.0 + turn.0, 43.0 + turn.1),
                (1.8, 1.8),
                white(1.0),
            );
        }
    }
}

fn mouth(frame: &mut Frame, pip: &Pip, face: Face, eye: Color, px: f32) {
    if pip.pose.yawn > 0.2 {
        let open = pip.pose.yawn;
        ellipse(
            frame,
            (64.0, 60.0),
            (2.5 + 2.0 * open, 1.5 + 3.5 * open),
            eye,
        );
        return;
    }
    let d = match face {
        Face::Rest => "M58 57.2Q64 61.6 70 57.2",
        Face::Think => "M59 59.2L69 57.6",
        Face::Greet => "M57 56.4Q64 63.6 71 56.4",
        Face::Sleep => "M61 58.4Q64 60 67 58.4",
        Face::Cheer => {
            fill_path(frame, "M56 55.6Q64 66.8 72 55.6Z", eye);
            return;
        }
    };
    line(frame, d, 2.8, eye, px);
}

/// The thought rising from its head.
fn dots(frame: &mut Frame, brand: Color) {
    for (x, y, radius, alpha) in [
        (102.0, 20.0, 3.2, 0.4),
        (111.0, 12.4, 4.2, 0.7),
        (121.0, 5.2, 5.0, 1.0),
    ] {
        ellipse(frame, (x, y), (radius, radius), Color { a: alpha, ..brand });
    }
}
