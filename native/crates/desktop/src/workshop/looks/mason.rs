//! Lays the blocks of a building: plain ones, shining ones, ones with a narrower top, glass, and groups of them
//! turned where they stand.

use crate::workshop::blocks::{Blocks, Place, Size, Top, SQUARE};
use crate::workshop::math::V3;

pub struct Mason {
    pub out: Blocks,
    pub glass: Blocks,
    /// The colours that get the grain of wood.
    wood: &'static [u32],
    /// Whether this lays what stands far off, which throws no shadow.
    far: bool,
    at: Place,
}

/// The numbers 0, 1, 2 and so on, `count` of them.
pub fn steps(count: u8) -> impl Iterator<Item = f32> {
    (0..count).map(f32::from)
}

/// One of `colors` by turns.
pub fn pick<const N: usize>(colors: [u32; N], at: f32) -> u32 {
    colors[at as usize % N]
}

impl Mason {
    pub fn new(wood: &'static [u32]) -> Self {
        Self {
            out: Blocks::default(),
            glass: Blocks::default(),
            wood,
            far: false,
            at: Place::HERE,
        }
    }

    /// Lays what stands round the building, far off.
    pub fn far() -> Self {
        Self {
            far: true,
            ..Self::new(&[])
        }
    }

    /// A plain block; wood where its colour is one.
    pub fn b(&mut self, size: Size, color: u32) {
        if self.far {
            self.out.far(&self.at, size, color, SQUARE);
        } else if self.wood.contains(&color) {
            self.out.wood(&self.at, size, color);
        } else {
            self.out.solid(&self.at, size, color);
        }
    }

    pub fn all(&mut self, blocks: &[(Size, u32)]) {
        for (size, color) in blocks {
            self.b(*size, *color);
        }
    }

    /// A block that shines.
    pub fn lit(&mut self, size: Size, color: u32) {
        self.out.lit(&self.at, size, color);
    }

    /// A block whose top keeps `across` of its width and `deep` of its depth.
    pub fn tp(&mut self, size: Size, color: u32, [across, deep]: [f32; 2]) {
        self.shaped(size, color, [across, deep, 0.0, 0.0]);
    }

    /// The same with its top pushed `along` and `back`, in units.
    pub fn pushed(&mut self, size: Size, color: u32, top: [f32; 2], [along, back]: [f32; 2]) {
        self.shaped(
            size,
            color,
            [top[0], top[1], along / size[3], back / size[5]],
        );
    }

    fn shaped(&mut self, size: Size, color: u32, top: Top) {
        if self.far {
            self.out.far(&self.at, size, color, top);
        } else {
            self.out.narrowed(&self.at, size, color, top);
        }
    }

    /// A block out in space, lit as by day whatever the hour.
    pub fn sunny(&mut self, size: Size, color: u32) {
        self.out.sunny(&self.at, size, color);
    }

    /// The same that shines.
    pub fn lit_tp(&mut self, size: Size, color: u32, [across, deep]: [f32; 2]) {
        self.out
            .lit_narrowed(&self.at, size, color, [across, deep, 0.0, 0.0]);
    }

    /// Part of the ceiling: the sun goes through it.
    pub fn ceil(&mut self, size: Size, color: u32) {
        self.out.ceiling(&self.at, size, color);
    }

    pub fn clear(&mut self, size: Size, color: u32, alpha: f32) {
        self.glass.clear(&self.at, size, color, alpha);
    }

    /// Whatever `lay` puts down stands at `to`, turned round the upright, tipped forward and rolled.
    pub fn at(&mut self, to: V3, [round, forward, roll]: V3, lay: impl FnOnce(&mut Self)) {
        let before = self.at;
        self.at = before
            .moved(to[0], to[1], to[2])
            .turned(round)
            .nodding(forward)
            .leaning(roll);
        lay(self);
        self.at = before;
    }

    /// Whatever `lay` puts down is `by` times as large.
    pub fn larger(&mut self, by: f32, lay: impl FnOnce(&mut Self)) {
        let before = self.at;
        self.at = before.sized(by);
        lay(self);
        self.at = before;
    }

    /// Blocks that were laid for themselves.
    pub fn put(&mut self, blocks: &Blocks) {
        self.out.put_at(&self.at, blocks);
    }

    /// A wheel seen from the front: its middle, how far it reaches, and its colour.
    pub fn wheel(&mut self, [x, y, z]: V3, reach: f32, color: u32) {
        let side = [-reach, -reach, -0.5, reach * 2.0, reach * 2.0, 1.0];
        self.at([x, y, z + 0.5], [0.0; 3], |m| m.b(side, color));
        self.at([x, y, z + 0.5], [0.0, 0.0, 0.785], |m| m.b(side, color));
        self.b([x - 0.9, y - 0.9, z + 1.0, 1.8, 1.8, 0.4], 0xc9_ced3);
    }

    /// A wall along the width with a window cut out: the window's left, bottom, width and height.
    pub fn holed(&mut self, [x, y, z, w, h, d]: Size, color: u32, [hx, hy, hw, hh]: [f32; 4]) {
        self.b([x, y, z, hx - x, h, d], color);
        self.b([hx + hw, y, z, x + w - hx - hw, h, d], color);
        self.b([hx, y, z, hw, hy - y, d], color);
        self.b([hx, hy + hh, z, hw, y + h - hy - hh, d], color);
    }
}
