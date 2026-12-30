//! Who looks how.

use super::body::{Agent, Hair, Spec};
use crate::pane::Kind;

const SKIN: [u32; 6] = [
    0xf1_c9a5, 0xe0_ac86, 0xc6_8e63, 0xa5_714a, 0x8a_5a3c, 0x5a_3a26,
];
/// Charcoal, navy, teal, brown, black and grey.
const SUIT: [u32; 6] = [
    0x33_373e, 0x25_334c, 0x26_3e44, 0x3b_3735, 0x24_262b, 0x52_5862,
];
/// White, blue and mint.
const SHIRT: [u32; 3] = [0xee_f1f0, 0xcf_dfea, 0xd5_e8df];
const SHOES: [u32; 3] = [0x14_1416, 0x14_1416, 0x2a_1d18];
const HAIR_COLOR: [u32; 5] = [0x3a_2618, 0x1b_1512, 0x14_100e, 0x7a_3b22, 0xa8_875a];
const GREY: u32 = 0x9c_9c98;
const CLOTH: [u32; 3] = [0x7f_a5a1, 0xb9_a48c, 0x8d_9fb8];
/// The hair that goes with the narrower build, and with the other.
const NARROW: [Hair; 5] = [Hair::Bun, Hair::Bob, Hair::Scarf, Hair::Curly, Hair::Bob];
const BROAD: [Hair; 6] = [
    Hair::Short,
    Hair::Crop,
    Hair::Part,
    Hair::Balding,
    Hair::Curly,
    Hair::Short,
];

/// Numbers that look random and are always the same for one seed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.roll() % from.len() as u64) as usize]
    }

    /// From `low` to `high`.
    fn within(&mut self, low: f32, high: f32) -> f32 {
        let part = (self.roll() % 1001) as f32 / 1000.0;
        low + (high - low) * part
    }

    fn coin(&mut self) -> bool {
        self.roll() >> 63 == 0
    }
}

fn hair_color(dice: &mut Dice, hair: Hair) -> u32 {
    match hair {
        Hair::Scarf => dice.pick(&CLOTH),
        Hair::Balding => GREY,
        Hair::Short if dice.roll() >> 62 == 0 => GREY,
        _ => dice.pick(&HAIR_COLOR),
    }
}

/// Shoulders, hips and jaw that go with the build.
fn frame(dice: &mut Dice, narrow: bool, build: f32) -> (f32, f32, f32) {
    if narrow {
        (
            dice.within(0.93, 0.94),
            dice.within(1.04, 1.05),
            dice.within(0.93, 0.95),
        )
    } else if build > 1.1 {
        (1.0, 1.0, dice.within(1.04, 1.05))
    } else {
        (1.0, 1.0, 1.0)
    }
}

/// The look of one worker: the same for the same number, so a session keeps its person. A helper wears no jacket and
/// rolled sleeves.
pub fn spec(id: u64, kind: Kind, helper: bool) -> Spec {
    let mut dice = Dice(id);
    let narrow = dice.coin();
    let height = dice.within(1.60, 1.88);
    let build = dice.within(0.88, 1.18);
    let belly = if build > 1.1 {
        dice.within(0.02, 0.03)
    } else {
        0.0
    };
    let hair = if narrow {
        dice.pick(&NARROW)
    } else {
        dice.pick(&BROAD)
    };
    let (shoulders, hips, jaw) = frame(&mut dice, narrow, build);
    let suit = dice.pick(&SUIT);
    let shirt = if helper {
        dice.pick(&SHIRT[..2])
    } else {
        dice.pick(&SHIRT)
    };
    let may_tie = !matches!(hair, Hair::Scarf | Hair::Bob | Hair::Bun);
    let tie = !helper && may_tie && dice.coin();
    Spec {
        height,
        build,
        shoulders,
        hips,
        belly,
        jaw,
        skin: dice.pick(&SKIN),
        hair,
        hair_color: hair_color(&mut dice, hair),
        jacket: (!helper).then_some(suit),
        shirt,
        trousers: suit,
        shoes: dice.pick(&SHOES),
        tie,
        rolled: helper,
        agent: match kind {
            Kind::Claude | Kind::Shell => Agent::Claude,
            Kind::Codex => Agent::Codex,
            Kind::Antigravity => Agent::Antigravity,
        },
    }
}
