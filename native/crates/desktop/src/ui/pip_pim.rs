//! Pim, a little courier: a bobble hat, a scarf too long for them and a satchel.

use super::pip::{ellipse, fill_path, white, Pip};
use super::pip_person::{body_shape, face, line, shoes, Kit, Person, Shown, Stance};
use super::pip_wear::{hex, Colors};
use crate::companion_prefs::Coat;
use iced::widget::canvas::Frame;

pub(super) const PIM: Person = Person {
    kit,
    body,
    head,
    cheeks: (31.0, 97.0),
    hover: 0.0,
    holds: true,
};

const HAIR_LEFT: &str = "M25 52C14 66 15 84 24 92Q26 84 33 82L34 56Z";
const HAIR_RIGHT: &str = "M103 52C114 66 113 84 104 92Q102 84 95 82L94 56Z";
const HAT: &str = "M22 52C21 29 39 18 64 18C89 18 107 29 106 52Q64 38 22 52Z";
const BAND: &str = "M19 43Q64 23 109 43Q112 50 108 55Q64 38 20 55Q16 50 19 43Z";
const WISP: &str = "M28 53Q36 46 50 45Q44 49 43 53Q36 51 28 58Z";
const SCARF: &str = "M35 96Q64 108 93 96Q98 103 93 108Q64 121 35 108Q30 103 35 96Z";
/// The loose end of the scarf and its fringe: hanging, flying and drooping.
const END: (&str, &str) = (
    "M46 104Q28 108 22 119L35 123Q39 113 52 111Z",
    "M32 122l-2 4M26 120l-3 4",
);
const END_UP: (&str, &str) = (
    "M42 103Q20 100 6 90L2 102Q18 112 38 112Z",
    "M5 92l-5 -3M3.5 97l-5 -1.5",
);
const END_DOWN: (&str, &str) = (
    "M48 106Q34 110 33 122L45 123Q45 114 54 111Z",
    "M42 122v4M36 122v4",
);
const BAG: &str = "M84 108Q84 105 87 105H105Q108 105 108 108V117Q108 121 104 121H88Q84 121 84 117Z";
const FLAP: &str = "M84 108Q84 105 87 105H105Q108 105 108 108V111Q96 116 84 111Z";

fn kit(wear: Colors, pip: &Pip) -> Kit {
    let (skin, hair, scarf, bag, shoe) = match pip.coat {
        Coat::Pine => (0xe3a878, 0x3b2a22, 0xf27d52, 0x9b6840, 0x27433b),
        Coat::Plum => (0xa9714c, 0x22151a, 0xf5c04a, 0x5f4a3a, 0x3f2c57),
        _ => (0xffd9bb, 0x9a5530, 0x2f9c8f, 0x8d5a3b, 0x5a3b28),
    };
    Kit {
        skin: hex(skin),
        hair: hex(hair),
        sleeve: wear.accent,
        rest: wear.body,
        shoe: hex(shoe),
        pop: hex(scarf),
        extra: hex(bag),
        rim: None,
    }
}

fn body(frame: &mut Frame, wear: Colors, kit: Kit, stance: Stance, px: f32) {
    body_shape(frame, wear.body);
    shoes(frame, kit.shoe);
    if stance != Stance::Work {
        line(frame, "M47 99L93 109", 3.6, kit.shoe, px);
        fill_path(frame, BAG, kit.extra);
        fill_path(frame, FLAP, white(0.25));
        ellipse(frame, (96.0, 113.5), (2.4, 2.4), hex(0xfbbf24));
    }
}

fn head(frame: &mut Frame, shown: &Shown, px: f32) {
    let (wear, kit) = (shown.wear, shown.kit);
    fill_path(frame, HAIR_LEFT, kit.hair);
    fill_path(frame, HAIR_RIGHT, kit.hair);
    ellipse(frame, (64.0, 68.0), (41.0, 36.0), kit.skin);
    let (bobble, (end, fringe)) = match shown.stance {
        Stance::Sleep => ((30.0, 23.0), END),
        Stance::Worried => ((82.0, 17.0), END_DOWN),
        Stance::Cheer => ((64.0, 11.0), END_UP),
        Stance::Sit | Stance::Work => ((64.0, 14.0), END),
    };
    fill_path(frame, HAT, wear.body);
    // The bobble is the hat's colour washed towards white.
    ellipse(frame, bobble, (12.0, 11.5), wear.body);
    ellipse(frame, bobble, (12.0, 11.5), white(0.6));
    ellipse(
        frame,
        (bobble.0 - 3.0, bobble.1 - 3.0),
        (6.0, 5.0),
        white(0.7),
    );
    fill_path(frame, BAND, wear.accent);
    line(
        frame,
        "M31 43v7M47 37.5v7M64 35.5v7M81 37.5v7M97 43v7",
        2.6,
        white(0.28),
        px,
    );
    fill_path(frame, WISP, kit.hair);
    face(frame, shown, px);
    fill_path(frame, end, kit.pop);
    line(frame, fringe, 2.6, kit.pop, px);
    fill_path(frame, SCARF, kit.pop);
    line(frame, "M40 105Q64 113 88 105", 2.4, white(0.35), px);
}
