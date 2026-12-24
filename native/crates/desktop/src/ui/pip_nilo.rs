//! Nilo, cosy in a hoodie whose floppy tip perks, droops and flips with how Nilo feels.

use super::pip::{ellipse, fill_path, white, Pip};
use super::pip_person::{body_shape, face, line, shoes, Kit, Person, Shown, Stance};
use super::pip_wear::{hex, Colors};
use crate::companion_prefs::Coat;
use iced::widget::canvas::Frame;

pub(super) const NILO: Person = Person {
    kit,
    body,
    head,
    cheeks: (35.0, 93.0),
    hover: 0.0,
    holds: false,
};

const HOOD: &str =
    "M64 16C94 16 113 38 113 65C113 92 93 106 64 106C35 106 15 92 15 65C15 38 34 16 64 16Z";
const FRINGE: &str =
    "M27.5 66C27 46 43 36 64 36C85 36 101 46 100.5 66Q96 50 84 45Q80 52 66 53Q73 49 73 43Q58 56 41 49Q32 54 27.5 66Z";
const TIP: &str = "M76 19Q96 1 114 11Q122 19 113 27Q106 19 96 31Z";
const TIP_UP: &str = "M76 20Q88 -2 108 1Q117 4 111 12Q100 10 96 30Z";
const TIP_DOWN: &str = "M80 19Q120 14 128 60Q128 70 119 66Q114 36 96 33Z";
const POCKET: &str = "M54 110H74L79 119Q64 122 49 119Z";

fn kit(wear: Colors, pip: &Pip) -> Kit {
    let (skin, hair, pop, shoe) = match pip.coat {
        Coat::Ocean => (0xe3a878, 0x2f2430, 0xffb454, 0x2c3a5e),
        Coat::Dusk => (0xa9714c, 0x2a1a14, 0x8ff0cf, 0x4c3b86),
        _ => (0xffd9bb, 0x7a4632, 0xffd66b, 0x4a3350),
    };
    Kit {
        skin: hex(skin),
        hair: hex(hair),
        sleeve: wear.accent,
        rest: wear.body,
        shoe: hex(shoe),
        pop: hex(pop),
        extra: wear.shade,
        rim: None,
    }
}

fn body(frame: &mut Frame, wear: Colors, kit: Kit, _stance: Stance, _px: f32) {
    body_shape(frame, wear.body);
    fill_path(frame, POCKET, wear.shade);
    shoes(frame, kit.shoe);
}

fn head(frame: &mut Frame, shown: &Shown, px: f32) {
    let (wear, kit) = (shown.wear, shown.kit);
    let (tip, bobble) = match shown.stance {
        Stance::Cheer => (TIP_UP, (109.0, 6.0)),
        Stance::Worried | Stance::Sleep => (TIP_DOWN, (123.0, 67.0)),
        Stance::Sit | Stance::Work => (TIP, (114.0, 22.0)),
    };
    fill_path(frame, tip, wear.body);
    ellipse(frame, bobble, (7.0, 7.0), kit.pop);
    fill_path(frame, HOOD, wear.body);
    ellipse(frame, (64.0, 68.0), (41.0, 36.0), wear.shade);
    ellipse(frame, (64.0, 70.0), (37.0, 32.0), kit.skin);
    fill_path(frame, FRINGE, kit.hair);
    face(frame, shown, px);
    if !matches!(shown.stance, Stance::Work | Stance::Worried) {
        line(
            frame,
            "M55 103Q53 108 55 112M73 103Q75 108 73 112",
            2.4,
            white(0.95),
            px,
        );
        ellipse(frame, (55.0, 113.0), (2.3, 2.8), white(1.0));
        ellipse(frame, (73.0, 113.0), (2.3, 2.8), white(1.0));
    }
}
