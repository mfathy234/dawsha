//! The toy in the person's hand while they walk inside. A hit makes a worker wobble and complain; its session never
//! hears of it.

use super::blocks::{Blocks, Place, Size};
use super::camera::{Camera, Sight};

/// How long a blow takes, and when in it the toy lands.
const SWING: f32 = 0.42;
const LANDS: f32 = 0.15;
/// How near a worker has to stand.
pub const REACH: f32 = 44.0;

/// What the person holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Toy {
    #[default]
    Hammer,
    Slipper,
}

const HAMMER: [(Size, u32); 5] = [
    ([-0.6, -6.0, -0.6, 1.2, 11.0, 1.2], 0xe8_b04a),
    ([-1.9, 3.6, -3.4, 3.8, 3.8, 6.8], 0xe0_4b3c),
    ([-2.2, 3.3, -4.6, 4.4, 4.4, 1.4], 0xff_d166),
    ([-2.2, 3.3, 3.2, 4.4, 4.4, 1.4], 0xff_d166),
    ([-1.0, -6.2, -1.0, 2.0, 1.4, 2.0], 0xe0_4b3c),
];
const SLIPPER: [(Size, u32); 5] = [
    ([-1.9, -5.0, -0.5, 3.8, 11.6, 1.0], 0x2f_9e8f),
    ([-1.5, -4.6, -0.7, 3.0, 10.8, 0.3], 0xf4_ddb8),
    ([-2.1, 2.4, -1.9, 4.2, 1.5, 0.7], 0x26_5fb0),
    ([-2.1, 2.4, -1.4, 0.5, 1.5, 1.2], 0x26_5fb0),
    ([1.6, 2.4, -1.4, 0.5, 1.5, 1.2], 0x26_5fb0),
];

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
            Toy::Hammer => Toy::Slipper,
            Toy::Slipper => Toy::Hammer,
        };
    }

    pub fn moves(&self) -> bool {
        self.swing.is_some()
    }

    /// Goes on by `dt`. True in the moment it lands.
    pub fn step(&mut self, dt: f32) -> bool {
        let Some(before) = self.swing else {
            return false;
        };
        let now = before + dt;
        self.swing = (now < SWING).then_some(now);
        before < LANDS && now >= LANDS
    }

    /// How far it is brought down: 0 at rest, 1 where it lands.
    fn down(&self) -> f32 {
        match self.swing {
            None => 0.0,
            Some(t) if t < LANDS => (t / LANDS).powi(2),
            Some(t) => 1.0 - ((t - LANDS) / (SWING - LANDS)).min(1.0),
        }
    }

    /// Draws it before the eyes, at the lower right. `still` leaves the blow out.
    pub fn draw(&self, out: &mut Blocks, sight: &Sight, camera: &Camera, still: bool) {
        let down = if still { 0.0 } else { self.down() };
        let sway = if still { 0.0 } else { camera.sway() };
        let hand = Place::facing(sight.eye, sight.right, sight.up, sight.back)
            .moved(1.75 - down * 0.9, -0.95 + sway * 0.12, -3.3 - down * 0.5)
            .turned(0.35)
            .nodding(-0.25 - down * 1.25)
            .leaning(-0.16 + down * 0.4)
            .sized(0.17);
        let blocks = match self.toy {
            Toy::Hammer => HAMMER,
            Toy::Slipper => SLIPPER,
        };
        for (size, color) in blocks {
            out.solid(&hand, size, color);
        }
    }
}
