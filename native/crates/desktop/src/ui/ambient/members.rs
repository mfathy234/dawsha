//! The sisters' own lights, from the colours their keys carry: Harbor's fall from above with one lamp low on the
//! right, Hearth's embers low on the left, and Aurora's slanted ribbon near the top.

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
        Member::Lantern | Member::Aurora => Vec::new(),
    }
}

/// A light across the whole window that changes along one direction: colour and strength at places along it.
pub(super) struct Sheet {
    /// How far one share of the width and of the height move along it.
    step: (f32, f32),
    stops: [(f32, [u8; 3], f32); 4],
}

impl Sheet {
    /// Lays the light over `color`, mixing neighbouring stops by their strength so a clear stop lends no colour.
    pub(super) fn lay(&self, u: f32, v: f32, color: &mut [f32; 3]) {
        let at = 0.5 + (u - 0.5) * self.step.0 + (v - 0.5) * self.step.1;
        let after = self.stops.iter().position(|stop| at < stop.0);
        let (from, to) = match after {
            Some(0) => (self.stops[0], self.stops[0]),
            Some(next) => (self.stops[next - 1], self.stops[next]),
            None => (self.stops[3], self.stops[3]),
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
                ],
            })
        }
        Member::Lantern | Member::Hearth => None,
    }
}
