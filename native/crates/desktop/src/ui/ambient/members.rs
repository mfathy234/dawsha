//! The sisters' own lights, from the colours their keys carry: Harbor's fall from above with one lamp low on the
//! right, Hearth's embers low on the left, Aurora's slanted ribbon near the top, Blossom's five petals, Eclipse's
//! thin ring, Reef's glow from below, Dusk's horizon, Glacier's column of ice, Fold's creased
//! corner and Crystal's four soft pools of colour.

use super::{Key, Lamp};
use crate::theme::lantern::Member;

/// The window the lights are drawn for, which their sizes and the ribbon's slant are shares of.
const WIDE: f32 = 1500.0;
const TALL: f32 = 900.0;

/// The sine and cosine of the ribbon's 168 degrees.
const SLANT: (f32, f32) = (0.207_911_7, 0.978_147_6);

pub(super) fn lamps(key: Key) -> Vec<Lamp> {
    let of = |dark: f32, light: f32| if key.light { light } else { dark };
    let radii = |x: f32, y: f32| (x / WIDE, y / TALL);
    match key.member {
        Member::Harbor => vec![Lamp::falling(
            (1.0, 1.04),
            radii(560.0, 300.0),
            key.second,
            of(0.26, 0.32),
        )],
        Member::Hearth => vec![
            Lamp::falling(
                (0.30, 1.10),
                radii(1100.0, 300.0),
                key.second,
                of(0.16, 0.28),
            ),
            Lamp::falling((0.0, 1.08), radii(760.0, 520.0), key.main, of(0.34, 0.38)),
        ],
        Member::Blossom => PETALS
            .iter()
            .enumerate()
            .map(|(index, &(at, (wide, tall)))| {
                let (color, strength) = if index % 2 == 0 {
                    (key.main, of(0.20, 0.34))
                } else {
                    (key.second, of(0.14, 0.24))
                };
                Lamp::falling(at, radii(wide, tall), color, strength)
            })
            .collect(),
        Member::Reef => {
            // The bloom on the left is deeper water: the same light, darker.
            let deep = if key.light {
                key.main
            } else {
                key.main.map(|c| c / 5 * 3)
            };
            vec![
                Lamp::falling((0.80, 1.04), (0.21, 0.154), key.second, of(0.14, 0.22)),
                Lamp::falling((0.22, 1.08), (0.288, 0.216), deep, of(0.36, 0.34)),
                Lamp::falling((0.5, 1.18), (0.84, 0.385), key.main, of(0.34, 0.42)),
            ]
        }
        Member::Dusk => vec![Lamp::falling(
            (0.5, 0.82),
            (0.525, 0.075),
            key.second,
            of(0.16, 0.28),
        )],
        Member::Glacier => vec![Lamp::falling(
            (0.93, 0.40),
            (0.135, 0.60),
            key.second,
            of(0.16, 0.32),
        )],
        Member::Fold => vec![Lamp::falling(
            (1.0, 0.0),
            radii(620.0, 420.0),
            key.second,
            of(0.14, 0.18),
        )],
        Member::Crystal => {
            let between = std::array::from_fn(|i| key.main[i].midpoint(key.second[i]));
            vec![
                Lamp::falling((0.35, 1.12), (0.62, 0.55), key.main, of(0.11, 0.28)),
                Lamp::falling((1.0, 0.92), (0.55, 0.75), key.second, of(0.19, 0.40)),
                Lamp::falling((0.66, 0.10), (0.48, 0.62), between, of(0.17, 0.34)),
                Lamp::falling((0.08, -0.02), (0.58, 0.85), key.main, of(0.23, 0.48)),
            ]
        }
        Member::Lantern
        | Member::Aurora
        | Member::Eclipse
        | Member::Notebook
        | Member::Corkboard
        | Member::Frontpage
        | Member::Pixel => Vec::new(),
        // Where the board was wiped, a little chalk stays.
        Member::Chalkboard if key.light => Vec::new(),
        Member::Chalkboard => [
            ((0.30, 0.70), (0.60, 0.40)),
            ((0.78, 0.25), (0.40, 0.50)),
            ((0.55, 0.95), (0.30, 0.20)),
        ]
        .into_iter()
        .map(|(at, radii)| Lamp::falling(at, radii, [255; 3], 0.06))
        .collect(),
    }
}

/// Where each petal of Blossom's light lies, as a share of the window, and its radii.
const PETALS: [((f32, f32), (f32, f32)); 5] = [
    ((0.08, 0.04), (420.0, 210.0)),
    ((0.34, -0.04), (340.0, 170.0)),
    ((0.60, 0.08), (460.0, 200.0)),
    ((0.84, -0.02), (380.0, 190.0)),
    ((1.0, 0.22), (360.0, 240.0)),
];

/// A colour and its strength at a place along a light.
type Stop = (f32, [u8; 3], f32);

/// Lays the light at `at` over `color`, mixing neighbouring stops by their strength so a clear stop lends no colour.
fn lay(stops: &[Stop], at: f32, color: &mut [f32; 3]) {
    let after = stops.iter().position(|stop| at < stop.0);
    let last = stops.len() - 1;
    let (from, to) = match after {
        Some(0) => (stops[0], stops[0]),
        Some(next) => (stops[next - 1], stops[next]),
        None => (stops[last], stops[last]),
    };
    let share = if to.0 > from.0 {
        (at - from.0) / (to.0 - from.0)
    } else {
        0.0
    };
    let strength = from.2 + (to.2 - from.2) * share;
    for (channel, value) in color.iter_mut().enumerate() {
        let lit = f32::from(from.1[channel]) * from.2 * (1.0 - share)
            + f32::from(to.1[channel]) * to.2 * share;
        *value = *value * (1.0 - strength) + lit;
    }
}

/// Eclipse's light: a thin ring round a sun just above the window, and its glow.
pub(super) struct Ring {
    stops: [Stop; 5],
}

impl Ring {
    const MIDDLE: (f32, f32) = (0.78 * WIDE, -60.0);

    pub(super) fn lay(&self, u: f32, v: f32, color: &mut [f32; 3]) {
        let far = (u * WIDE - Self::MIDDLE.0).hypot(v * TALL - Self::MIDDLE.1);
        lay(&self.stops, far, color);
    }
}

pub(super) fn ring(key: Key) -> Option<Ring> {
    (key.member == Member::Eclipse).then_some(Ring {
        stops: [
            (208.0, key.main, 0.0),
            (214.0, key.main, 0.50),
            (232.0, key.main, 0.21),
            (330.0, key.second, 0.10),
            (620.0, key.second, 0.0),
        ],
    })
}

/// A light across the whole window that changes along one direction: colour and strength at places along it.
pub(super) struct Sheet {
    /// How far one share of the width and of the height move along it.
    step: (f32, f32),
    stops: [Stop; 5],
}

impl Sheet {
    pub(super) fn lay(&self, u: f32, v: f32, color: &mut [f32; 3]) {
        let at = 0.5 + (u - 0.5) * self.step.0 + (v - 0.5) * self.step.1;
        lay(&self.stops, at, color);
    }
}

pub(super) fn sheet(key: Key) -> Option<Sheet> {
    let of = |dark: f32, light: f32| if key.light { light } else { dark };
    match key.member {
        Member::Harbor => Some(Sheet {
            step: (0.0, 1.0),
            stops: [
                (0.0, key.main, of(0.26, 0.34)),
                (0.34, key.main, of(0.05, 0.06)),
                (0.60, key.main, 0.0),
                (1.0, key.main, 0.0),
                (1.0, key.main, 0.0),
            ],
        }),
        Member::Aurora => {
            let (across, down) = (WIDE * SLANT.0, TALL * SLANT.1);
            let length = across + down;
            Some(Sheet {
                step: (across / length, down / length),
                stops: [
                    (0.02, key.main, 0.0),
                    (0.11, key.main, of(0.24, 0.32)),
                    (0.23, key.second, of(0.26, 0.32)),
                    (0.40, key.second, 0.0),
                    (1.0, key.second, 0.0),
                ],
            })
        }
        Member::Dusk => Some(Sheet {
            step: (0.0, 1.0),
            stops: [
                (0.54, key.main, 0.0),
                (0.73, key.main, of(0.15, 0.34)),
                (0.81, key.second, of(0.20, 0.44)),
                (0.86, key.second, 0.0),
                (1.0, key.second, 0.0),
            ],
        }),
        Member::Glacier => Some(Sheet {
            step: (1.0, 0.0),
            stops: [
                (0.86, key.main, 0.0),
                (0.90, key.main, of(0.05, 0.18)),
                (0.935, key.main, of(0.24, 0.55)),
                (0.97, key.main, of(0.05, 0.18)),
                (1.0, key.main, 0.0),
            ],
        }),
        Member::Fold => Some(Sheet {
            // From the top right corner down to the left, so the crease runs at 45 degrees.
            step: (-WIDE / (WIDE + TALL), TALL / (WIDE + TALL)),
            stops: [
                (0.0, key.main, of(0.20, 0.28)),
                (0.186, key.main, of(0.10, 0.14)),
                (0.194, key.main, of(0.26, 0.34)),
                (0.202, key.main, 0.0),
                (1.0, key.main, 0.0),
            ],
        }),
        Member::Lantern
        | Member::Hearth
        | Member::Blossom
        | Member::Eclipse
        | Member::Reef
        | Member::Crystal
        | Member::Notebook
        | Member::Chalkboard
        | Member::Corkboard
        | Member::Frontpage
        | Member::Pixel => None,
    }
}
