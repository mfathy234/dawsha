//! Bit, a little engineer: silver hair, a visor pushed up, a dark jacket with a light rim and a prompt badge.

use super::pip::{ellipse, fill_path, white, Pip};
use super::pip_person::{body_shape, face, line, shoes, Kit, Person, Shown, Stance};
use super::pip_wear::{hex, Colors};
use crate::companion_prefs::Coat;
use iced::widget::canvas::Frame;

pub(super) const BIT: Person = Person {
    kit,
    body,
    head,
    cheeks: (33.0, 95.0),
    holds: false,
    hover: 0.0,
};

const BACK: &str = "M64 21C93 21 112 39 112 66L109 89L96 83L32 83L19 89L16 66C16 39 35 21 64 21Z";
const FRINGE: &str =
    "M24 70C20 40 38 24 64 24C86 24 100 32 105 48L110 40Q112 58 103 66L97 48L84 45L72 52L70 45L45 48L33 52Z";
const LOCK: &str = "M56 25L74 13L72 22L84 18L74 29Z";
const RIM: &str = "M41 104Q43 90 64 90Q85 90 87 104V113Q87 124 64 124Q41 124 41 113Z";
const VISOR: &str = "M23 43Q64 29 105 43L103 52Q64 40 25 52Z";

fn kit(wear: Colors, pip: &Pip) -> Kit {
    let (skin, hair, shoe, rim) = match pip.coat {
        Coat::Slate => (0xe3a878, 0xd3dae6, 0x1f2430, 0xcbd5e1),
        Coat::Paper => (0xa9714c, 0x2b2f38, 0x2b2f38, 0x8a93a6),
        _ => (0xffd9bb, 0xc7cfdd, 0x14171e, 0xaeb8c8),
    };
    Kit {
        skin: hex(skin),
        hair: hex(hair),
        sleeve: wear.body,
        rest: wear.body,
        shoe: hex(shoe),
        pop: wear.accent,
        extra: hex(rim),
        rim: Some(hex(rim)),
    }
}

fn body(frame: &mut Frame, wear: Colors, kit: Kit, _stance: Stance, px: f32) {
    fill_path(frame, RIM, kit.extra);
    body_shape(frame, wear.body);
    line(frame, "M64 97V119", 2.2, kit.extra, px);
    // The prompt on the chest.
    fill_path(
        frame,
        "M68 103Q68 101 70 101H81Q83 101 83 103V112Q83 114 81 114H70Q68 114 68 112Z",
        hex(0x0b0d12),
    );
    line(
        frame,
        "M71 104.5L74.5 107.5L71 110.5M76 111H80",
        1.8,
        kit.pop,
        px,
    );
    shoes(frame, kit.shoe);
}

fn head(frame: &mut Frame, shown: &Shown, px: f32) {
    let kit = shown.kit;
    fill_path(frame, BACK, kit.hair);
    ellipse(frame, (64.0, 70.0), (38.0, 33.0), kit.skin);
    fill_path(frame, FRINGE, kit.hair);
    fill_path(frame, LOCK, kit.hair);
    fill_path(frame, VISOR, hex(0x171b24));
    line(frame, "M29 47Q64 35 99 47", 3.2, kit.pop, px);
    ellipse(frame, (23.0, 49.0), (5.0, 6.5), kit.extra);
    ellipse(frame, (105.0, 49.0), (5.0, 6.5), kit.extra);
    line(frame, "M82 38L90 40", 2.6, white(0.7), px);
    face(frame, shown, px);
}
