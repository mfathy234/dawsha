//! Everything in the workshop is a coloured block. This holds them as the graphics card reads them.

use super::math::V3;

/// Numbers the graphics card reads for one block.
pub const NUMBERS: usize = 20;

/// Where a group of blocks stands, how it is turned and how large it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    x: V3,
    y: V3,
    z: V3,
    at: V3,
}

fn along(a: V3, by: f32, b: V3, and: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] * by + b[i] * and)
}

impl Place {
    pub const HERE: Self = Self {
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
        z: [0.0, 0.0, 1.0],
        at: [0.0; 3],
    };

    /// Facing the camera, with its own axes given.
    pub fn facing(at: V3, right: V3, up: V3, back: V3) -> Self {
        Self {
            x: right,
            y: up,
            z: back,
            at,
        }
    }

    pub fn point(&self, x: f32, y: f32, z: f32) -> V3 {
        [0, 1, 2].map(|i| self.at[i] + self.x[i] * x + self.y[i] * y + self.z[i] * z)
    }

    pub fn moved(self, x: f32, y: f32, z: f32) -> Self {
        Self {
            at: self.point(x, y, z),
            ..self
        }
    }

    pub fn turned(self, by: f32) -> Self {
        let (s, c) = by.sin_cos();
        Self {
            x: along(self.x, c, self.z, -s),
            z: along(self.x, s, self.z, c),
            ..self
        }
    }

    pub fn nodding(self, by: f32) -> Self {
        let (s, c) = by.sin_cos();
        Self {
            y: along(self.y, c, self.z, s),
            z: along(self.y, -s, self.z, c),
            ..self
        }
    }

    pub fn leaning(self, by: f32) -> Self {
        let (s, c) = by.sin_cos();
        Self {
            x: along(self.x, c, self.y, s),
            y: along(self.x, -s, self.y, c),
            ..self
        }
    }

    /// Pressed flat to `by` of its height.
    pub fn pressed(self, by: f32) -> Self {
        Self {
            y: self.y.map(|v| v * by),
            ..self
        }
    }

    pub fn sized(self, by: f32) -> Self {
        let grow = |axis: V3| axis.map(|v| v * by);
        Self {
            x: grow(self.x),
            y: grow(self.y),
            z: grow(self.z),
            ..self
        }
    }
}

/// `0xrrggbb` in the light the graphics card adds up in.
pub fn linear(rgb: u32) -> V3 {
    [16, 8, 0].map(|shift| {
        let v = f32::from(u8::try_from(rgb >> shift & 0xff).unwrap_or_default()) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// `part` of the way from `a` to `b`.
pub fn mix(a: u32, b: u32, part: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |held, shift| {
        let v = |c: u32| (c >> shift & 0xff) as f32;
        let mixed = (v(a) + (v(b) - v(a)) * part).round().clamp(0.0, 255.0) as u32;
        held | mixed << shift
    })
}

/// A number from 0 to 1 that is always the same for `n`.
pub fn chance(n: f32) -> f32 {
    let s = (n * 127.1).sin() * 43_758.547;
    s - s.floor()
}

/// The corner nearest the start of all axes, then width, height and depth.
pub type Size = [f32; 6];
/// The top of a block: how much of its width and of its depth is left, and how far it is pushed along each, in
/// widths and depths.
pub type Top = [f32; 4];
pub const SQUARE: Top = [1.0, 1.0, 0.0, 0.0];

/// Blocks, as the numbers the graphics card reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blocks(pub Vec<f32>);

impl Blocks {
    fn put(&mut self, place: &Place, size: Size, rgb: u32, kind: f32) {
        self.shaped(place, size, rgb, kind, SQUARE);
    }

    fn shaped(&mut self, place: &Place, [x, y, z, w, h, d]: Size, rgb: u32, kind: f32, top: Top) {
        let corner = place.point(x, y, z);
        let [r, g, b] = linear(rgb);
        for i in 0..3 {
            self.0
                .extend([place.x[i] * w, place.y[i] * h, place.z[i] * d, corner[i]]);
        }
        self.0.extend([r, g, b, kind]);
        self.0.extend(top);
    }

    /// A solid block whose top is narrower or pushed aside. Its edges stay sharp.
    pub fn narrowed(&mut self, place: &Place, size: Size, rgb: u32, top: Top) {
        self.shaped(place, size, rgb, 0.2, top);
    }

    /// The same, shining its own colour.
    pub fn lit_narrowed(&mut self, place: &Place, size: Size, rgb: u32, top: Top) {
        self.shaped(place, size, rgb, 1.0, top);
    }

    /// A block that takes light and throws a shadow.
    pub fn solid(&mut self, place: &Place, size: Size, rgb: u32) {
        self.put(place, size, rgb, 0.0);
    }

    /// A solid block with the grain of wood.
    pub fn wood(&mut self, place: &Place, size: Size, rgb: u32) {
        self.put(place, size, rgb, 0.1);
    }

    /// A solid block that is one of many in a figure, so its own edges stay sharp.
    pub fn part(&mut self, place: &Place, size: Size, rgb: u32) {
        self.put(place, size, rgb, 0.2);
    }

    /// A block over everything that lets the sun through.
    pub fn ceiling(&mut self, place: &Place, size: Size, rgb: u32) {
        self.put(place, size, rgb, 0.4);
    }

    /// A block that stands far off: it takes light and shadow, and throws none.
    pub fn far(&mut self, place: &Place, size: Size, rgb: u32, top: Top) {
        self.shaped(place, size, rgb, 0.4, top);
    }

    /// A block out in space, lit as by day whatever the hour.
    pub fn sunny(&mut self, place: &Place, size: Size, rgb: u32) {
        self.put(place, size, rgb, 0.45);
    }

    /// The sky round an eye at `eye`: a block seen from within, which the shader paints behind everything.
    pub fn sky(&mut self, [x, y, z]: V3) {
        let all = [x + 100.0, y - 100.0, z - 100.0, -200.0, 200.0, 200.0];
        self.put(&Place::HERE, all, 0, 3.0);
    }

    /// A block that shines its own colour.
    pub fn lit(&mut self, place: &Place, size: Size, rgb: u32) {
        self.put(place, size, rgb, 1.0);
    }

    /// A see-through block; only for the list of clear ones.
    pub fn clear(&mut self, place: &Place, size: Size, rgb: u32, alpha: f32) {
        self.put(place, size, rgb, alpha.clamp(0.0, 1.0));
    }

    /// A round glow on a flat block; only for the list of clear ones. `strength` is up to 1.
    pub fn glow(&mut self, place: &Place, size: Size, rgb: u32, strength: f32) {
        self.put(place, size, rgb, 1.0 + strength.clamp(0.01, 1.0));
    }

    /// The parts of these plain, straight blocks that lie between two corners, by their x and z.
    pub fn cut(&self, from: (f32, f32), to: (f32, f32)) -> Self {
        let mut kept = Self::default();
        for block in self.0.as_chunks::<NUMBERS>().0 {
            let mut block = *block;
            let mut within = true;
            for (long, start, least, most) in [(0, 3, from.0, to.0), (10, 11, from.1, to.1)] {
                let end = (block[start] + block[long]).min(most);
                block[start] = block[start].max(least);
                block[long] = end - block[start];
                within &= block[long] > 0.0;
            }
            if within {
                kept.0.extend(block);
            }
        }
        kept
    }

    /// Those that begin at least this high.
    pub fn over(&self, high: f32) -> Self {
        let blocks = self.0.as_chunks::<NUMBERS>().0.iter();
        Self(blocks.filter(|b| b[7] >= high).flatten().copied().collect())
    }

    /// Moves all of them along the width.
    pub fn shift(&mut self, by: f32) {
        for block in self.0.as_chunks_mut::<NUMBERS>().0 {
            block[3] += by;
        }
    }

    /// Puts blocks that were laid around the start of all axes where `place` is.
    pub fn put_at(&mut self, place: &Place, blocks: &Self) {
        for block in blocks.0.as_chunks::<NUMBERS>().0 {
            let mut block = *block;
            let was = block;
            for i in 0..3 {
                for j in 0..4 {
                    let axes = [place.x[i], place.y[i], place.z[i]];
                    let along: f32 = axes.iter().zip(0..3).map(|(a, k)| a * was[k * 4 + j]).sum();
                    block[i * 4 + j] = along + if j == 3 { place.at[i] } else { 0.0 };
                }
            }
            self.0.extend(block);
        }
    }

    pub fn count(&self) -> usize {
        self.0.len() / NUMBERS
    }
}
