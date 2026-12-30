//! The agents' logos on the badges, as flat shapes. One unit goes from the middle of a logo to its edge.

use super::super::blocks::mix;
use super::body::Agent;
use std::f32::consts::TAU;

type Dot = [f32; 2];

/// One flat shape of a logo: its corners in order round the first one, and a colour for each.
pub struct Plate {
    pub corners: Vec<(Dot, u32)>,
    /// Whether it lies on the rest of the logo.
    pub over: bool,
}

impl Plate {
    fn new(corners: impl IntoIterator<Item = Dot>, color: impl Fn(Dot) -> u32) -> Self {
        Self {
            corners: corners.into_iter().map(|dot| (dot, color(dot))).collect(),
            over: false,
        }
    }
}

fn disc(middle: Dot, radius: f32, sides: usize) -> Vec<Dot> {
    let corner = |i: usize| {
        let (sin, cos) = (i as f32 / sides as f32 * TAU).sin_cos();
        [middle[0] + radius * cos, middle[1] + radius * sin]
    };
    (0..sides).map(corner).collect()
}

/// A straight stroke, half as wide as given at its start and at its end.
fn stroke(from: Dot, to: Dot, wide: [f32; 2]) -> [Dot; 4] {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let long = dx.hypot(dy).max(1e-6);
    let (x, y) = (-dy / long, dx / long);
    [
        [from[0] + x * wide[0], from[1] + y * wide[0]],
        [from[0] - x * wide[0], from[1] - y * wide[0]],
        [to[0] - x * wide[1], to[1] - y * wide[1]],
        [to[0] + x * wide[1], to[1] + y * wide[1]],
    ]
}

/// The rays of Claude's burst: the angle in degrees and how long.
const RAYS: [[f32; 2]; 13] = [
    [90.0, 1.0],
    [62.0, 0.93],
    [35.0, 0.97],
    [8.0, 0.96],
    [-20.0, 0.92],
    [-48.0, 0.98],
    [-76.0, 0.90],
    [-104.0, 0.97],
    [-132.0, 0.93],
    [-160.0, 0.98],
    [172.0, 0.90],
    [146.0, 0.97],
    [118.0, 0.92],
];

fn claude() -> Vec<Plate> {
    let clay = |_: Dot| 0xd9_7757;
    let mut plates = vec![Plate::new(disc([0.0; 2], 0.26, 14), clay)];
    plates.extend(RAYS.map(|[angle, long]| {
        let (sin, cos) = angle.to_radians().sin_cos();
        let tip = [long * cos, long * sin];
        Plate::new(stroke([0.0; 2], tip, [0.115, 0.065]), clay)
    }));
    plates
}

/// A cloud with a prompt in it.
fn codex() -> Vec<Plate> {
    let blue = |dot: Dot| mix(0x39_41ff, 0xb1_a7ff, (dot[1] * 0.55 + 0.5).clamp(0.0, 1.0));
    let mut plates = vec![Plate::new(disc([0.0; 2], 0.7, 18), blue)];
    plates.extend((0..6).map(|i| {
        let (sin, cos) = (i as f32 * 60.0 + 30.0).to_radians().sin_cos();
        Plate::new(disc([0.5 * cos, 0.5 * sin], 0.46, 14), blue)
    }));
    let prompt = [
        ([-0.40, 0.30], [-0.12, 0.02]),
        ([-0.12, 0.06], [-0.40, -0.24]),
        ([0.06, -0.24], [0.42, -0.24]),
    ];
    plates.extend(prompt.map(|(from, to)| Plate {
        over: true,
        ..Plate::new(stroke(from, to, [0.075; 2]), |_| 0xff_ffff)
    }));
    plates
}

/// Half of Antigravity's arch, from its left foot to its top: across, up and half as wide as it is there.
const ARCH: [[f32; 3]; 6] = [
    [-0.92, -0.78, 0.03],
    [-0.62, -0.62, 0.13],
    [-0.42, -0.20, 0.19],
    [-0.28, 0.28, 0.20],
    [-0.13, 0.62, 0.19],
    [0.0, 0.70, 0.20],
];
/// The colours along the whole arch.
const RAINBOW: [u32; 10] = [
    0x42_85f4, 0x3f_8cf0, 0x35_a77c, 0x7f_b93a, 0xfb_bc04, 0xfb_a404, 0xf2_702c, 0xea_4335,
    0xb4_58a8, 0x5f_7df0,
];

fn antigravity() -> Vec<Plate> {
    let right = ARCH.iter().rev().skip(1).map(|&[x, y, wide]| [-x, y, wide]);
    let line: Vec<[f32; 3]> = ARCH.into_iter().chain(right).collect();
    let sides: Vec<[Dot; 2]> = (0..line.len())
        .map(|i| {
            let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
            let [x, y, wide] = line[i];
            let [left, right, ..] = stroke([x, y], [x + b[0] - a[0], y + b[1] - a[1]], [wide; 2]);
            [left, right]
        })
        .collect();
    let bands = sides.windows(2).zip(RAINBOW);
    bands
        .map(|(ends, color)| {
            Plate::new([ends[0][0], ends[0][1], ends[1][1], ends[1][0]], |_| color)
        })
        .collect()
}

pub fn logo(agent: Agent) -> Vec<Plate> {
    match agent {
        Agent::Claude => claude(),
        Agent::Codex => codex(),
        Agent::Antigravity => antigravity(),
    }
}
