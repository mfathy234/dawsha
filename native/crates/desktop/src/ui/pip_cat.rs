//! Mishmish, the apricot cat: Pip's sister in line and proportion, with pointed ears, tabby marks, whiskers and a
//! curled tail that give it an outline of its own. The art is drawn a little small about the ground, so its ears
//! keep the same room above them that Pip's head has for a hop.

use super::pip::{
    ellipse, fill_path, gaze, lips, stroke_path, turned, white, yawn, Eyes, Mouth, Pip,
};
use super::pip_cat_wear;
use super::pip_mien;
use super::pip_wear::Colors;
use super::svg_path::svg_path;
use crate::companion::Mood;
use iced::widget::canvas::{Frame, LineCap, Path, Stroke};
use iced::{Color, Point, Vector};

/// The art's square, in its own units, times the cat's share of it.
const ART_SIDE: f32 = 128.0 / ROOM;
/// The size of the cat against the art's square.
const ROOM: f32 = 0.92;
const ABOUT: (f32, f32) = (64.0, 124.0);
const TAIL_ROOT: (f32, f32) = (82.0, 108.0);

const HEAD: &str = "M64 30C87 30 104 41 108 60C110.5 71 110 81 103 90C94 101 81 107 64 107C47 107 34 101 25 90C18 81 17.5 71 20 60C24 41 41 30 64 30Z";
const EAR_LEFT: &str = "M22 60C18 42 19 22 23 10Q26 4 32 8C43 15 53 24 60 33Z";
const EAR_RIGHT: &str = "M106 60C110 42 109 22 105 10Q102 4 96 8C85 15 75 24 68 33Z";
const INNER_LEFT: &str = "M28 44C26 33 26 24 28.5 17Q30 15 32.5 17C38 21 43 26 47 32Q37 36 28 44Z";
const INNER_RIGHT: &str =
    "M100 44C102 33 102 24 99.5 17Q98 15 95.5 17C90 21 85 26 81 32Q91 36 100 44Z";
// The outer edge of each ear, up to its lining, drawn again so a hat's brim goes behind it.
const TIP_LEFT: &str =
    "M22 56C18 40 19 22 23 10Q26 4 32 8C37 11.5 41 15 45 19L32.5 17Q30 15 28.5 17C26 24 26 33 28 44Z";
const TIP_RIGHT: &str =
    "M106 56C110 40 109 22 105 10Q102 4 96 8C91 11.5 87 15 83 19L95.5 17Q98 15 99.5 17C102 24 102 33 100 44Z";
const STRIPES: [&str; 5] = [
    "M59.5 31Q64 29.5 68.5 31L65.3 43Q64 45 62.7 43Z",
    "M48 33.5Q51.5 31.5 55 32.5L54 40.5Q52.8 42.5 51.6 40.6Z",
    "M80 33.5Q76.5 31.5 73 32.5L74 40.5Q75.2 42.5 76.4 40.6Z",
    "M19.8 65Q27 64.5 32 70Q26 71 19.4 70.5Z",
    "M108.2 65Q101 64.5 96 70Q102 71 108.6 70.5Z",
];
const BODY_SIT: &str = "M45 103Q47 92 64 92Q81 92 83 103V112Q83 122 64 122Q45 122 45 112Z";
const BIB: &str = "M51 102Q55 111 58 108L61 114L64 110L67 114L70 108Q73 111 77 102Z";
/// Out from the seat and curled over at its end, beyond the reach of the whiskers.
const TAIL_SIT: &str =
    "M78 112C104 124 129 116 128 94C127.5 82 117 79 115.5 86C115 91.5 119.5 93 121 90C122 102 108 109 80 102Z";
const TAIL_SLEEP: &str =
    "M99 104C118 104 122 124 92 125C72 126 52 124 45 119C41 113 49 110 54 115C66 119 86 119 96 113Z";
const NOSE: &str = "M59.5 77.5Q64 75 68.5 77.5Q68 80.5 64 82.5Q60 80.5 59.5 77.5Z";
/// One shape for both sides of the muzzle, so nothing shows where they meet.
const MUZZLE: &str = "M45 85.5C45 80 50 77 56 77Q61 77 64 79.5Q67 77 72 77C78 77 83 80 83 85.5C83 91 78 94 72 94Q67 94 64 92Q61 94 56 94C50 94 45 91 45 85.5Z";
const MOUTH_SMILE: &str = "M64 82.5v3M55.5 85.5q3.5 5 8.5 0q5 5 8.5 0";
const MOUTH_FLAT: &str = "M59 89.5h10";
/// Two a side, from beside the muzzle to just past the cheek.
const WHISKERS: [&str; 4] = [
    "M33 83Q24 81 14 81.5",
    "M34 89Q26 89.5 17 93",
    "M95 83Q104 81 114 81.5",
    "M94 89Q102 89.5 111 93",
];
/// Narrower than this on screen, the whiskers are left out.
const WHISKERS_FROM: f32 = 40.0;

pub(super) fn draw(
    frame: &mut Frame,
    pip: Pip,
    (asleep, eyes, mouth): (bool, Eyes, Mouth),
    wear: Colors,
    scale: f32,
) {
    frame.translate(Vector::new(ABOUT.0, ABOUT.1));
    frame.scale(ROOM);
    frame.translate(Vector::new(-ABOUT.0, -ABOUT.1));
    let px = scale * ROOM;
    if asleep {
        sleeping(frame, pip, eyes, mouth, wear, px);
    } else {
        sitting(frame, pip, eyes, mouth, wear, px);
    }
}

fn sitting(frame: &mut Frame, pip: Pip, eyes: Eyes, mouth: Mouth, wear: Colors, px: f32) {
    let pose = pip.pose;
    turned(frame, TAIL_ROOT, pose.tail, |f| {
        fill_path(f, TAIL_SIT, wear.accent);
    });
    fill_path(frame, BODY_SIT, wear.body);
    fill_path(frame, BIB, white(0.5));
    frame.with_save(|f| {
        f.translate(Vector::new(pose.nod.0, pose.nod.1));
        dressed_head(f, pip, eyes, mouth, wear, px);
    });
    paw(frame, (53.0, 119.0 - pose.paws.0), wear, px);
    paw(frame, (75.0, 119.0 - pose.paws.1), wear, px);
}

fn sleeping(frame: &mut Frame, pip: Pip, eyes: Eyes, mouth: Mouth, wear: Colors, px: f32) {
    ellipse(frame, (64.0, 112.0), (37.0, 11.0), wear.body);
    frame.with_save(|f| {
        f.translate(Vector::new(0.0, 25.0));
        f.scale_nonuniform(Vector::new(1.0, 0.8));
        dressed_head(f, pip, eyes, mouth, wear, px);
    });
    // The tail comes round the front, over the paws.
    paw(frame, (44.0, 118.5), wear, px);
    fill_path(frame, TAIL_SLEEP, wear.accent);
}

/// The head with what it wears; the ears stand in front of a hat's brim.
fn dressed_head(frame: &mut Frame, pip: Pip, eyes: Eyes, mouth: Mouth, wear: Colors, px: f32) {
    head(frame, pip, eyes, mouth, wear, px);
    pip_cat_wear::draw(frame, pip.accessory, wear, px);
    if pip_cat_wear::is_hat(pip.accessory) {
        fill_path(frame, TIP_LEFT, wear.accent);
        fill_path(frame, TIP_RIGHT, wear.accent);
    }
}

fn inner_ears(frame: &mut Frame, wear: Colors) {
    for ear in [INNER_LEFT, INNER_RIGHT] {
        fill_path(frame, ear, faded(wear.cheek, 0.8));
    }
}

fn paw(frame: &mut Frame, (x, y): (f32, f32), wear: Colors, px: f32) {
    ellipse(frame, (x, y), (9.0, 6.0), wear.accent);
    ellipse(frame, (x, y + 1.6), (6.0, 3.4), white(0.45));
    let toes = Stroke::default()
        .with_color(wear.accent)
        .with_width((1.4 * px).max(0.5))
        .with_line_cap(LineCap::Round);
    for dx in [-2.0, 2.0] {
        let toe = Path::line(Point::new(x + dx, y + 2.0), Point::new(x + dx, y + 4.6));
        frame.stroke(&toe, toes);
    }
}

fn head(frame: &mut Frame, pip: Pip, eyes: Eyes, mouth: Mouth, wear: Colors, px: f32) {
    fill_path(frame, EAR_LEFT, wear.accent);
    fill_path(frame, EAR_RIGHT, wear.accent);
    fill_path(frame, HEAD, wear.body);
    inner_ears(frame, wear);
    for stripe in STRIPES {
        fill_path(frame, stripe, faded(wear.accent, 0.75));
    }
    fill_path(frame, MUZZLE, white(0.5));
    // Pip's line, thinned on a small cat so its face does not fill in.
    let line = (4.4 * px).clamp(0.9, 2.2);
    gaze(frame, eyes, wear, pip.look, &pip, px);
    let warm = pip_mien::blush(pip.pose.mien);
    let cheek = (7.5 + warm.0, 4.4 + warm.1);
    ellipse(frame, (28.0, 82.0), cheek, faded(wear.cheek, 0.75));
    ellipse(frame, (100.0, 82.0), cheek, faded(wear.cheek, 0.75));
    whiskers(frame, wear, px);
    fill_path(frame, NOSE, between(wear.cheek, wear.ink, 0.25));
    if pip.pose.yawn > 0.2 {
        yawn(frame, pip.pose.yawn, wear);
    } else if pip.mood == Mood::Waiting {
        stroke_path(frame, "M64 82.5v3", line, wear.ink);
        meow(frame, wear);
    } else if !lips(frame, wear, &pip, px, 82.0) {
        mouth_of(frame, mouth, wear, line);
    }
    pip_mien::worn_flower(frame, pip.pose.mien, (86.0, 32.0));
}

fn whiskers(frame: &mut Frame, wear: Colors, px: f32) {
    if px * ART_SIDE < WHISKERS_FROM {
        return;
    }
    let stroke = Stroke::default()
        .with_color(between(wear.accent, wear.ink, 0.15))
        .with_width((1.6 * px).clamp(0.6, 1.3))
        .with_line_cap(LineCap::Round);
    for whisker in WHISKERS {
        frame.stroke(&svg_path(whisker), stroke);
    }
}

/// A cat smiles at rest, shows the tip of its tongue while it concentrates and opens its mouth to call.
fn mouth_of(frame: &mut Frame, mouth: Mouth, wear: Colors, line: f32) {
    match mouth {
        Mouth::Flat => stroke_path(frame, MOUTH_FLAT, line, wear.ink),
        Mouth::Smile => stroke_path(frame, MOUTH_SMILE, line, wear.ink),
        Mouth::Pant => {
            ellipse(frame, (66.0, 90.5), (3.6, 4.2), wear.cheek);
            stroke_path(frame, MOUTH_SMILE, line, wear.ink);
        }
    }
}

/// The open mouth of a meow.
fn meow(frame: &mut Frame, wear: Colors) {
    ellipse(frame, (64.0, 91.0), (5.0, 6.0), wear.ink);
    ellipse(frame, (64.0, 93.8), (3.2, 2.6), wear.cheek);
}

fn faded(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

fn between(a: Color, b: Color, share: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * share;
    Color::from_rgb(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}
