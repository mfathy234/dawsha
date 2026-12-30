//! The tables of hair and of each agent's marks.

use super::body::{Agent, Hair};

pub struct HairStyle {
    /// Where the hair begins, from the chin (0) to the crown (1), by the angle from the nose in degrees.
    pub line: &'static [[f32; 2]],
    pub thick: f32,
    pub top: f32,
    /// How much thicker on one side.
    pub lean: f32,
    pub lumps: f32,
    /// The height under which it hangs straight down.
    pub hang: Option<f32>,
    pub ears: bool,
    /// A scarf, not hair.
    pub cloth: bool,
}

const SHORT: &[[f32; 2]] = &[
    [0.0, 0.80],
    [35.0, 0.80],
    [60.0, 0.70],
    [80.0, 0.60],
    [95.0, 0.53],
    [115.0, 0.36],
    [180.0, 0.28],
];
const CROP: &[[f32; 2]] = &[
    [0.0, 0.82],
    [35.0, 0.82],
    [60.0, 0.72],
    [80.0, 0.61],
    [95.0, 0.54],
    [115.0, 0.38],
    [180.0, 0.30],
];
const PART: &[[f32; 2]] = &[
    [0.0, 0.78],
    [35.0, 0.79],
    [60.0, 0.69],
    [80.0, 0.60],
    [95.0, 0.53],
    [115.0, 0.36],
    [180.0, 0.27],
];
const BALDING: &[[f32; 2]] = &[
    [0.0, 0.985],
    [40.0, 0.97],
    [58.0, 0.80],
    [75.0, 0.62],
    [95.0, 0.53],
    [115.0, 0.38],
    [180.0, 0.30],
];
const BUN: &[[f32; 2]] = &[
    [0.0, 0.80],
    [40.0, 0.79],
    [60.0, 0.68],
    [85.0, 0.57],
    [100.0, 0.44],
    [120.0, 0.30],
    [180.0, 0.24],
];
const CURLY: &[[f32; 2]] = &[
    [0.0, 0.77],
    [40.0, 0.76],
    [60.0, 0.66],
    [85.0, 0.56],
    [100.0, 0.46],
    [180.0, 0.30],
];
const BOB: &[[f32; 2]] = &[
    [0.0, 0.76],
    [30.0, 0.76],
    [44.0, 0.69],
    [56.0, 0.32],
    [70.0, 0.14],
    [180.0, 0.10],
];
const SCARF: &[[f32; 2]] = &[
    [0.0, 0.80],
    [36.0, 0.79],
    [47.0, 0.62],
    [54.0, 0.34],
    [62.0, 0.12],
    [75.0, 0.02],
    [180.0, -0.02],
];

fn plain(line: &'static [[f32; 2]], thick: f32, top: f32) -> HairStyle {
    HairStyle {
        line,
        thick,
        top,
        lean: 0.0,
        lumps: 0.0,
        hang: None,
        ears: true,
        cloth: false,
    }
}

pub fn hair(hair: Hair) -> HairStyle {
    match hair {
        Hair::Short => plain(SHORT, 0.013, 0.012),
        Hair::Crop => plain(CROP, 0.005, 0.003),
        Hair::Part => HairStyle {
            lean: 0.45,
            ..plain(PART, 0.015, 0.018)
        },
        Hair::Balding => plain(BALDING, 0.007, 0.0),
        Hair::Bun => plain(BUN, 0.011, 0.008),
        Hair::Curly => HairStyle {
            lumps: 0.16,
            ..plain(CURLY, 0.034, 0.03)
        },
        Hair::Bob => HairStyle {
            hang: Some(0.46),
            ears: false,
            ..plain(BOB, 0.013, 0.010)
        },
        Hair::Scarf => HairStyle {
            ears: false,
            cloth: true,
            ..plain(SCARF, 0.011, 0.006)
        },
    }
}

/// An agent's colour, the colour of its tie and the colours down its lanyard.
pub struct Marks {
    pub color: u32,
    pub tie: u32,
    pub strap: &'static [u32],
}

pub fn marks(agent: Agent) -> Marks {
    match agent {
        Agent::Claude => Marks {
            color: 0xd9_7757,
            tie: 0xd9_7757,
            strap: &[0xd9_7757],
        },
        Agent::Codex => Marks {
            color: 0x5b_6cff,
            tie: 0x5b_6cff,
            strap: &[0x5b_6cff],
        },
        // A pale strap with four small marks of colour, and a plain tie.
        Agent::Antigravity => Marks {
            color: 0xfb_bc04,
            tie: 0xc9_a12c,
            strap: &[
                0xe9_e5d8, 0xf2_c23a, 0xe9_e5d8, 0xe0_6a5e, 0xe9_e5d8, 0x6f_9ff0, 0xe9_e5d8,
                0x5f_b57c,
            ],
        },
    }
}
