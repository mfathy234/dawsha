//! Quill, a small writer: hair up in a bun with a pencil through it, a soft wrap and a notebook.

use super::pip::{ellipse, fill_path, white, Pip};
use super::pip_person::{body_shape, face, line, shoes, Kit, Person, Shown, Stance};
use super::pip_wear::{hex, Colors};
use crate::companion_prefs::Coat;
use iced::widget::canvas::Frame;

pub(super) const QUILL: Person = Person {
    kit,
    body,
    head,
    cheeks: (33.0, 95.0),
    holds: true,
    hover: 0.0,
};

const BACK: &str =
    "M64 25C93 25 111 43 111 69C111 84 106 93 97 97L31 97C22 93 17 84 17 69C17 43 35 25 64 25Z";
const FRINGE: &str =
    "M25 68C23 43 40 29 64 29C89 29 106 44 103 68Q101 55 90 49Q74 58 52 47Q44 56 33 56Q27 60 25 68Z";
const WRAP: &str =
    "M45 93Q64 103 83 93Q96 100 100 113Q84 108 74 110L64 119L54 110Q44 108 28 113Q32 100 45 93Z";
const HEM: &str = "M28 113Q44 108 54 110L64 119L74 110Q84 108 100 113";
const BOOK: &str = "M84 100Q84 98 86 98H108Q110 98 110 100V118Q110 120 108 120H86Q84 120 84 118Z";

fn kit(wear: Colors, pip: &Pip) -> Kit {
    let (skin, hair, jumper, shoe, book) = match pip.coat {
        Coat::Oat => (0xe3a878, 0x4a2c22, 0xd97a56, 0x6b4a35, 0xc4623f),
        Coat::Umber => (0xa9714c, 0x2a1812, 0xf3e3c8, 0x4a3024, 0xe0a33c),
        _ => (0xffd9bb, 0x9a4f30, 0xf6ead4, 0x6b4a35, 0x3f7f73),
    };
    Kit {
        skin: hex(skin),
        hair: hex(hair),
        sleeve: hex(jumper),
        rest: wear.body,
        shoe: hex(shoe),
        pop: hex(0xf2b441),
        extra: hex(book),
        rim: None,
    }
}

fn body(frame: &mut Frame, _wear: Colors, kit: Kit, _stance: Stance, _px: f32) {
    body_shape(frame, kit.sleeve);
    shoes(frame, kit.shoe);
}

fn head(frame: &mut Frame, shown: &Shown, px: f32) {
    let (wear, kit) = (shown.wear, shown.kit);
    ellipse(frame, (64.0, 26.5), (16.0, 11.0), kit.hair);
    fill_path(frame, BACK, kit.hair);
    ellipse(frame, (64.0, 70.0), (38.0, 33.0), kit.skin);
    fill_path(frame, FRINGE, kit.hair);
    line(frame, "M36 41Q43 34 52 32", 3.4, white(0.25), px);
    // The pencil through the bun.
    line(frame, "M44 32L86 17", 5.0, kit.pop, px);
    line(frame, "M86 17L90 15.5", 4.0, hex(0x4a3024), px);
    line(frame, "M42 32.8L44 32", 5.0, hex(0xf08a8a), px);
    face(frame, shown, px);
    fill_path(frame, WRAP, wear.body);
    line(frame, HEM, 2.6, hex(0xf8ecd4), px);
    ellipse(frame, (64.0, 103.0), (4.0, 4.0), wear.shade);
    if !matches!(shown.stance, Stance::Work | Stance::Sleep) {
        fill_path(frame, BOOK, kit.extra);
        line(frame, "M89 102V119", 2.2, white(0.55), px);
        line(frame, "M94 107H104M94 112H101", 2.0, white(0.85), px);
    }
}
