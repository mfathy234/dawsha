//! Fen, who grows a sprout: it stands up, droops, curls for sleep and blooms for a cheer.

use super::pip::{ellipse, fill_path, white, Pip};
use super::pip_person::{body_shape, face, line, shoes, Kit, Person, Shown, Stance};
use super::pip_wear::{hex, Colors};
use crate::companion_prefs::Coat;
use iced::widget::canvas::Frame;

pub(super) const FEN: Person = Person {
    kit,
    body,
    head,
    cheeks: (33.0, 95.0),
    hover: 0.0,
    holds: false,
};

const HAIR: &str =
    "M64 22C98 22 116 45 114 70C113 87 110 99 99 100Q89 101 88 90H40Q39 101 29 100C18 99 15 87 14 70C12 45 30 22 64 22Z";
const FRINGE: &str =
    "M24 68C23 41 41 30 64 30C87 30 105 41 104 68Q98 55 90 49Q87 57 76 49Q70 58 61 50Q52 56 42 46Q37 58 24 68Z";
const DUNGAREES: &str = "M50 101H78V108H84V112Q84 121 64 121Q44 121 44 112V108H50Z";

fn kit(wear: Colors, pip: &Pip) -> Kit {
    let (skin, hair, leaf, stem, shirt, shoe) = match pip.coat {
        Coat::Coral => (0xe3a878, 0xe26d5c, 0x86d66c, 0x4f9e43, 0xfff0e2, 0x3a3f52),
        Coat::Twilight => (0xa9714c, 0x5a4b9c, 0x9be27a, 0x62b24c, 0xefe9fb, 0x332a57),
        _ => (0xffd9bb, 0x2f6f68, 0x8fdc6a, 0x5fae45, 0xf6ecd8, 0x6b4a35),
    };
    Kit {
        skin: hex(skin),
        hair: hex(hair),
        sleeve: hex(shirt),
        rest: wear.body,
        shoe: hex(shoe),
        pop: hex(leaf),
        extra: hex(stem),
        rim: None,
    }
}

fn body(frame: &mut Frame, wear: Colors, kit: Kit, _stance: Stance, px: f32) {
    body_shape(frame, kit.sleeve);
    fill_path(frame, DUNGAREES, wear.body);
    line(frame, "M51 108L47 97M77 108L81 97", 5.0, wear.body, px);
    ellipse(frame, (53.0, 107.0), (2.6, 2.6), hex(0xfbbf24));
    ellipse(frame, (75.0, 107.0), (2.6, 2.6), hex(0xfbbf24));
    line(frame, "M57 113H71", 2.6, wear.shade, px);
    shoes(frame, kit.shoe);
}

fn head(frame: &mut Frame, shown: &Shown, px: f32) {
    let kit = shown.kit;
    fill_path(frame, HAIR, kit.hair);
    ellipse(frame, (64.0, 70.0), (39.0, 33.0), kit.skin);
    fill_path(frame, FRINGE, kit.hair);
    line(frame, "M34 36Q42 29 52 27", 3.4, white(0.3), px);
    sprout(frame, shown.stance, kit, px);
    face(frame, shown, px);
}

fn sprout(frame: &mut Frame, stance: Stance, kit: Kit, px: f32) {
    let (stalk, leaves): (&str, [&str; 2]) = match stance {
        Stance::Worried => (
            "M64 25Q65 9 80 12",
            [
                "M79 11Q93 9 96 25Q82 26 79 11Z",
                "M76 11Q73 20 81 28Q89 21 79 11Z",
            ],
        ),
        Stance::Sleep => (
            "M64 25Q61 11 74 11",
            [
                "M73 11Q84 2 94 13Q83 21 73 11Z",
                "M72 11Q66 17 72 24Q80 19 72 11Z",
            ],
        ),
        Stance::Cheer => (
            "M64 26Q63 18 64 13",
            [
                "M63 20Q46 6 36 18Q47 30 63 20Z",
                "M65 20Q82 6 92 18Q81 30 65 20Z",
            ],
        ),
        Stance::Sit | Stance::Work => (
            "M64 26Q61 18 65 10",
            [
                "M64 13Q56 -2 40 4Q44 20 64 13Z",
                "M65 11Q72 -1 87 3Q84 18 65 11Z",
            ],
        ),
    };
    line(frame, stalk, 3.6, kit.extra, px);
    for leaf in leaves {
        fill_path(frame, leaf, kit.pop);
    }
    if stance == Stance::Cheer {
        for (dx, dy) in [
            (0.0, -7.0),
            (6.7, -2.2),
            (4.1, 5.7),
            (-4.1, 5.7),
            (-6.7, -2.2),
        ] {
            ellipse(frame, (64.0 + dx, 10.0 + dy), (5.4, 5.4), white(1.0));
        }
        ellipse(frame, (64.0, 10.0), (4.6, 4.6), hex(0xfbbf24));
    }
}
