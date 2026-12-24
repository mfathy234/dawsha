//! Nova, a tiny explorer in a bubble helmet and a cape, who never quite touches the ground.

use super::pip::{ellipse, fill_path, white, Pip};
use super::pip_person::{body_shape, face, line, Kit, Person, Shown, Stance};
use super::pip_wear::{hex, Colors};
use crate::companion_prefs::Coat;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::{Color, Point};

pub(super) const NOVA: Person = Person {
    kit,
    body,
    head,
    cheeks: (33.0, 95.0),
    holds: false,
    hover: 7.0,
};

const CAPE: &str = "M48 97Q30 100 10 118Q28 114 34 121Q44 112 54 118L74 118Q84 112 94 121Q100 114 118 118Q98 100 80 97Z";
const BACK: &str = "M64 30C88 30 104 45 104 68Q104 84 96 90L32 90Q24 84 24 68C24 45 40 30 64 30Z";
const FRINGE: &str =
    "M27 68C26 45 42 33 64 33C86 33 102 45 101 66Q92 50 78 47Q84 40 92 34Q72 30 62 46Q46 56 36 54Q29 59 27 68Z";

fn kit(wear: Colors, pip: &Pip) -> Kit {
    let (skin, hair, cape) = match pip.coat {
        Coat::Nebula => (0xe3a878, 0x2f2a55, 0x5bb8f5),
        Coat::Comet => (0xa9714c, 0x1f1830, 0xff8a6b),
        _ => (0xffd9bb, 0x6f5bd6, 0x8b6cf0),
    };
    Kit {
        skin: hex(skin),
        hair: hex(hair),
        sleeve: wear.body,
        rest: wear.body,
        shoe: hex(0xffa54f),
        pop: hex(0xffc24b),
        extra: hex(cape),
        rim: None,
    }
}

fn body(frame: &mut Frame, wear: Colors, kit: Kit, _stance: Stance, px: f32) {
    fill_path(frame, CAPE, kit.extra);
    body_shape(frame, wear.body);
    line(frame, "M47 113Q64 118 81 113", 3.0, white(0.85), px);
    ellipse(frame, (64.0, 106.0), (4.4, 4.4), kit.pop);
    for x in [53.0, 75.0] {
        ellipse(frame, (x, 120.0), (8.0, 6.0), kit.shoe);
        ellipse(frame, (x - 2.5, 118.0), (3.0, 1.8), white(0.45));
    }
}

fn head(frame: &mut Frame, shown: &Shown, px: f32) {
    let (wear, kit) = (shown.wear, shown.kit);
    let bubble = Path::circle(Point::new(64.0, 63.0), 45.5);
    frame.fill(
        &bubble,
        Color {
            a: 0.3,
            ..hex(0x9fd8ff)
        },
    );
    fill_path(frame, BACK, kit.hair);
    ellipse(frame, (64.0, 69.0), (37.0, 32.0), kit.skin);
    fill_path(frame, FRINGE, kit.hair);
    face(frame, shown, px);
    let rim = Stroke::default()
        .with_color(hex(0xd8efff))
        .with_width((4.0 * px).max(1.0));
    frame.stroke(&bubble, rim);
    line(frame, "M27 45Q33 29 49 22", 4.2, white(0.9), px);
    ellipse(frame, (101.0, 88.0), (3.0, 3.0), white(0.9));
    // The collar the helmet sits in.
    fill_path(
        frame,
        "M39 101Q64 112 89 101Q92 107 87 110Q64 120 41 110Q36 107 39 101Z",
        white(1.0),
    );
    line(frame, "M45 108Q64 115 83 108", 2.6, wear.shade, px);
}
