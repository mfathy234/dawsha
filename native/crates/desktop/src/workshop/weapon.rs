//! The toy in the person's hand while they walk inside. A hit makes a worker wobble and complain; its session never
//! hears of it.

use super::blocks::{Blocks, Place, Size};
use super::camera::{Camera, Sight};
use std::f32::consts::FRAC_PI_4;

/// How long a blow takes, and when in it the toy lands; the same for a shot, which leaves at once.
const BLOW: (f32, f32) = (0.42, 0.15);
const SHOT: (f32, f32) = (0.26, 0.001);
/// How long the barrel puffs.
const PUFF: f32 = 0.07;
/// What the person holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Toy {
    #[default]
    Bat,
    Slipper,
    Pistol,
}

/// A wooden bat, from its knob up to the round end. Each slab is drawn again an eighth of a turn round, so it is no box.
const BAT: [(Size, u32); 11] = [
    ([-0.95, -7.0, -0.95, 1.9, 0.9, 1.9], 0xb0_7a44),
    ([-0.55, -6.1, -0.55, 1.1, 1.3, 1.1], 0x2a_2d34),
    ([-0.6, -4.8, -0.6, 1.2, 1.3, 1.2], 0x34_3842),
    ([-0.55, -3.5, -0.55, 1.1, 1.3, 1.1], 0x2a_2d34),
    ([-0.6, -2.2, -0.6, 1.2, 1.9, 1.2], 0xd6_a262),
    ([-0.8, -0.3, -0.8, 1.6, 1.7, 1.6], 0xd9_a668),
    ([-1.05, 1.4, -1.05, 2.1, 1.7, 2.1], 0xdc_aa6d),
    ([-1.3, 3.1, -1.3, 2.6, 0.5, 2.6], 0xc2_3f34),
    ([-1.35, 3.6, -1.35, 2.7, 5.6, 2.7], 0xdf_ae72),
    ([-1.2, 9.2, -1.2, 2.4, 0.5, 2.4], 0xd9_a668),
    ([-0.85, 9.7, -0.85, 1.7, 0.3, 1.7], 0xd0_9a5a),
];
const SLIPPER: [(Size, u32); 5] = [
    ([-1.9, -5.0, -0.5, 3.8, 11.6, 1.0], 0x2f_9e8f),
    ([-1.5, -4.6, 0.4, 3.0, 10.8, 0.3], 0xf4_ddb8),
    ([-2.1, 1.2, 1.2, 4.2, 2.2, 0.7], 0x26_5fb0),
    ([-2.1, 1.2, 0.2, 0.5, 2.2, 1.2], 0x26_5fb0),
    ([1.6, 1.2, 0.2, 0.5, 2.2, 1.2], 0x26_5fb0),
];

/// A toy, and it looks like one: the barrel points along the start of its depth.
const PISTOL: [(Size, u32); 9] = [
    ([-1.5, 1.0, -8.0, 3.0, 3.2, 11.4], 0x2f_7fd6),
    ([-0.6, 4.2, -7.0, 1.2, 0.7, 9.4], 0xff_d166),
    ([-1.9, 0.6, -9.8, 3.8, 4.0, 2.0], 0xff_7a2f),
    ([-0.8, 1.8, -9.9, 1.6, 1.6, 0.2], 0x26_344a),
    ([-1.2, -5.4, 0.0, 2.4, 6.6, 3.2], 0xff_7a2f),
    ([-1.3, -5.8, -0.2, 2.6, 0.9, 3.6], 0x26_344a),
    ([-0.4, -1.8, -3.8, 0.8, 0.6, 4.0], 0x2f_7fd6),
    ([-0.4, -1.8, -4.2, 0.8, 3.0, 0.6], 0x2f_7fd6),
    ([-0.3, -0.9, -1.6, 0.6, 2.0, 0.6], 0xff_d166),
];
const PUFFS: Size = [-1.7, 0.8, -13.2, 3.4, 3.6, 2.6];

#[derive(Debug, Clone, Copy, Default)]
pub struct Weapon {
    toy: Toy,
    /// Seconds into a blow.
    swing: Option<f32>,
}

impl Weapon {
    /// Begins a blow, unless one is on its way.
    pub fn hit(&mut self) {
        if self.swing.is_none() {
            self.swing = Some(0.0);
        }
    }

    pub fn swap(&mut self) {
        self.toy = match self.toy {
            Toy::Bat => Toy::Slipper,
            Toy::Slipper => Toy::Pistol,
            Toy::Pistol => Toy::Bat,
        };
        self.swing = None;
    }

    /// Whether it fires instead of being swung.
    pub fn shoots(&self) -> bool {
        self.toy == Toy::Pistol
    }

    fn times(&self) -> (f32, f32) {
        if self.shoots() {
            SHOT
        } else {
            BLOW
        }
    }

    pub fn moves(&self) -> bool {
        self.swing.is_some()
    }

    /// Goes on by `dt`. True in the moment it lands.
    pub fn step(&mut self, dt: f32) -> bool {
        let Some(before) = self.swing else {
            return false;
        };
        let (long, lands) = self.times();
        let now = before + dt;
        self.swing = (now < long).then_some(now);
        before < lands && now >= lands
    }

    /// How far it is brought down: 0 at rest, 1 where it lands.
    fn down(&self) -> f32 {
        let (long, lands) = self.times();
        match self.swing {
            None => 0.0,
            Some(t) if t < lands => (t / lands).powi(2),
            Some(t) => 1.0 - ((t - lands) / (long - lands)).min(1.0),
        }
    }

    /// Draws it before the eyes, at the lower right. `still` leaves the blow out.
    pub fn draw(&self, out: &mut Blocks, sight: &Sight, camera: &Camera, still: bool) {
        let down = if still { 0.0 } else { self.down() };
        let sway = if still { 0.0 } else { camera.sway() };
        let eyes = Place::facing(sight.eye, sight.right, sight.up, sight.back);
        if self.shoots() {
            return self.pistol(out, &eyes, down, sway);
        }
        let hand = eyes
            .moved(1.75 - down * 0.9, -1.15 + sway * 0.12, -3.3 - down * 0.5)
            .turned(0.35)
            .nodding(-0.25 - down * 1.25)
            .leaning(-0.16 + down * 0.4)
            .sized(0.105);
        if self.toy == Toy::Bat {
            let round = hand.turned(FRAC_PI_4);
            for (size, color) in BAT {
                out.solid(&hand, size, color);
                out.solid(&round, size, color);
            }
            return;
        }
        for (size, color) in SLIPPER {
            out.solid(&hand, size, color);
        }
    }

    /// It points at the dot, and `kick` throws it back and up.
    fn pistol(&self, out: &mut Blocks, eyes: &Place, kick: f32, sway: f32) {
        let hand = eyes
            .moved(1.5, -1.2 + sway * 0.1 + kick * 0.12, -3.2 + kick * 0.45)
            .turned(0.12)
            .nodding(0.06 + kick * 0.35)
            .sized(0.105);
        for (size, color) in PISTOL {
            out.solid(&hand, size, color);
        }
        if kick > 0.0 && self.swing.is_some_and(|t| t < PUFF) {
            out.lit(&hand, PUFFS, 0xff_f1c4);
        }
    }
}
