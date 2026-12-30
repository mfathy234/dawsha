//! Builds a figure's surface out of rings, sheets and fans, and holds the finished numbers.

use super::super::blocks::linear;
use super::super::math::{cross, dot, V3};
use super::calc::{add, scale, signed_pow, sub};
use super::paint::Paint;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

/// Numbers for one point: place (3), normal (3), colour in linear light (3), first joint, second joint, share of the first.
pub const POINT: usize = 12;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<f32>,
    pub order: Vec<u32>,
}

impl Mesh {
    pub fn count(&self) -> usize {
        self.points.len() / POINT
    }

    fn push(&mut self, at: V3, normal: V3, color: u32, joints: [f32; 3]) {
        self.points.extend(at);
        self.points.extend(normal);
        self.points.extend(linear(color));
        self.points.extend(joints);
    }
}

/// A round cup of twelve sides, its middle at the origin, on joint 0.
pub fn cup(color: u32, inside: u32) -> Mesh {
    const SIDES: u32 = 12;
    let (foot, rim, high, low) = (0.029_f32, 0.036_f32, 0.094_f32, -0.047_f32);
    let profile = [
        (0.0, 0.0, color),
        (foot, 0.0, color),
        (rim, high, color),
        (rim - 0.004, high, color),
        (rim - 0.005, high - 0.014, inside),
        (0.0, high - 0.014, inside),
    ];
    let mut mesh = Mesh::default();
    for band in profile.windows(2) {
        let ((r0, y0, hex), (r1, y1, _)) = (band[0], band[1]);
        let long = (y1 - y0).hypot(r1 - r0).max(1e-6);
        let (out, up) = ((y1 - y0) / long, -(r1 - r0) / long);
        let first = mesh.count() as u32;
        for k in 0..SIDES {
            let (sin, cos) = (k as f32 / SIDES as f32 * TAU).sin_cos();
            let normal = [out * sin, up, out * cos];
            for (r, y) in [(r0, y0), (r1, y1)] {
                mesh.push([r * sin, low + y, r * cos], normal, hex, [0.0, 0.0, 1.0]);
            }
        }
        for k in 0..SIDES {
            let (a, b) = (first + k * 2, first + (k + 1) % SIDES * 2);
            mesh.order.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
    }
    mesh
}

/// Which two joints carry a point, and the share of the first.
#[derive(Debug, Clone, Copy)]
pub(super) enum Bind {
    One([f32; 3]),
    /// Passes from `upper` to `lower` over `half` to each side of the height `at`.
    Hinge {
        upper: usize,
        lower: usize,
        at: f32,
        half: f32,
    },
    /// From the pelvis below `from` to the spine above `to`.
    Waist {
        from: f32,
        to: f32,
    },
}

/// All of a point on one joint.
pub(super) fn on(joint: usize) -> Bind {
    pair(joint, joint, 1.0)
}

pub(super) fn pair(first: usize, second: usize, share: f32) -> Bind {
    Bind::One([first as f32, second as f32, share])
}

/// A ring of `sides` points round `center`, from the front towards +x; `e` above 2 squares it off.
pub(super) fn ring(center: V3, rx: f32, rz: f32, sides: usize, e: f32) -> Vec<V3> {
    (0..sides)
        .map(|k| {
            let (sin, cos) = (k as f32 / sides as f32 * TAU).sin_cos();
            [
                center[0] + rx * signed_pow(sin, 2.0 / e),
                center[1],
                center[2] + rz * signed_pow(cos, 2.0 / e),
            ]
        })
        .collect()
}

/// One ring of a tube. Its colour holds for the band above it.
pub(super) struct Ring {
    pub(super) points: Vec<V3>,
    pub(super) color: u32,
    pub(super) bind: Bind,
    pub(super) paint: Paint,
    /// Where the cap closes, when this ring is an end; its middle otherwise.
    pub(super) tip: Option<V3>,
}

impl Ring {
    pub(super) fn new(points: Vec<V3>, color: u32, bind: Bind) -> Self {
        Self {
            points,
            color,
            bind,
            paint: Paint::Plain,
            tip: None,
        }
    }

    fn middle(&self) -> V3 {
        let share = 1.0 / self.points.len() as f32;
        self.points
            .iter()
            .fold([0.0; 3], |held, p| add(held, scale(*p, share)))
    }
}

/// Where the points and faces stood when a part began.
pub(super) struct Mark {
    face: usize,
    point: usize,
}

#[derive(Default)]
pub(super) struct Shape {
    at: Vec<V3>,
    color: Vec<u32>,
    joints: Vec<[f32; 3]>,
    group: Vec<u32>,
    order: Vec<u32>,
    groups: u32,
}

/// The points of one ring of a tube, by ring and band colour.
type Made = HashMap<(usize, u32), Vec<u32>>;

impl Shape {
    pub(super) fn count(&self) -> usize {
        self.at.len()
    }

    pub(super) fn point(&mut self, at: V3, color: u32, joints: [f32; 3]) -> u32 {
        self.at.push(at);
        self.color.push(color);
        self.joints.push(joints);
        self.group.push(self.groups);
        (self.at.len() - 1) as u32
    }

    fn line(&mut self, points: &[V3], color: u32, bind: Bind) -> Vec<u32> {
        let mut made = Vec::with_capacity(points.len());
        for &p in points {
            made.push(self.point(p, color, bind.at(p)));
        }
        made
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.order.extend([a, b, c, a, c, d]);
    }

    pub(super) fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.order.extend([a, b, c]);
    }

    /// Starts a part with its own smooth normals.
    pub(super) fn begin(&mut self) -> Mark {
        self.groups += 1;
        Mark {
            face: self.order.len(),
            point: self.at.len(),
        }
    }

    /// Turns the part's faces so they look away from `reference`, or from the part's own middle.
    pub(super) fn end(&mut self, mark: Mark, reference: Option<V3>) {
        let middle = reference.unwrap_or_else(|| {
            let made = &self.at[mark.point..];
            let share = 1.0 / made.len().max(1) as f32;
            made.iter()
                .fold([0.0; 3], |held, p| add(held, scale(*p, share)))
        });
        let mut volume = 0.0;
        for face in self.order[mark.face..].as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| sub(self.at[face[i] as usize], middle));
            volume += dot(a, cross(b, c));
        }
        if volume < 0.0 {
            for face in self.order[mark.face..].as_chunks_mut::<3>().0 {
                face.swap(1, 2);
            }
        }
    }

    fn row(&mut self, made: &mut Made, rings: &[Ring], i: usize, color: u32) -> Vec<u32> {
        if let Some(row) = made.get(&(i, color)) {
            return row.clone();
        }
        let held = &rings[i];
        let mut row = Vec::with_capacity(held.points.len());
        for (k, &p) in held.points.iter().enumerate() {
            let painted = held.paint.color(p, k, color);
            row.push(self.point(p, painted, held.bind.at(p)));
        }
        made.insert((i, color), row.clone());
        row
    }

    fn cap(&mut self, held: &Ring, row: &[u32], color: u32, last: bool) {
        let middle = held.middle();
        let tip = held.tip.unwrap_or(middle);
        let center = self.point(tip, color, held.bind.at(middle));
        let sides = row.len();
        for k in 0..sides {
            let (a, b) = (row[k], row[(k + 1) % sides]);
            if last {
                self.tri(center, a, b);
            } else {
                self.tri(center, b, a);
            }
        }
    }

    /// A tube through the rings, closed at both ends when `capped`.
    pub(super) fn loft(&mut self, rings: &[Ring], capped: bool) {
        let mut made = Made::new();
        let last = rings.len() - 1;
        for (i, ring) in rings[..last].iter().enumerate() {
            let color = ring.color;
            let a = self.row(&mut made, rings, i, color);
            let b = self.row(&mut made, rings, i + 1, color);
            for (k, (&low, &high)) in a.iter().zip(&b).enumerate() {
                let next = (k + 1) % a.len();
                self.quad(low, a[next], b[next], high);
            }
        }
        if capped {
            let color = rings[0].color;
            let row = self.row(&mut made, rings, 0, color);
            self.cap(&rings[0], &row, color, false);
            let color = rings[last - 1].color;
            let row = self.row(&mut made, rings, last, color);
            self.cap(&rings[last], &row, color, true);
        }
    }

    /// A closed tube as a part of its own.
    pub(super) fn tube(&mut self, rings: &[Ring]) {
        let mark = self.begin();
        self.loft(rings, true);
        self.end(mark, None);
    }

    /// A sheet through rows of points, as a part of its own. Band `i` takes colour `i`, over and over.
    pub(super) fn sheet(&mut self, rows: &[Vec<V3>], colors: &[u32], bind: Bind, reference: V3) {
        let mark = self.begin();
        for (i, pair) in rows.windows(2).enumerate() {
            let color = colors[i % colors.len()];
            let a = self.line(&pair[0], color, bind);
            let b = self.line(&pair[1], color, bind);
            for k in 0..a.len() - 1 {
                self.quad(a[k], a[k + 1], b[k + 1], b[k]);
            }
        }
        self.end(mark, Some(reference));
    }

    /// Two lines of points joined, each in its own colour.
    pub(super) fn strip(&mut self, a: &[V3], color_a: u32, b: &[V3], color_b: u32, bind: Bind) {
        let a = self.line(a, color_a, bind);
        let b = self.line(b, color_b, bind);
        for i in 0..a.len() - 1 {
            self.quad(a[i], a[i + 1], b[i + 1], b[i]);
        }
    }

    /// A rim of points closed to a centre; `colors` go round the rim, over and over.
    pub(super) fn fan(&mut self, center: V3, color: u32, rim: &[V3], colors: &[u32], bind: Bind) {
        let middle = self.point(center, color, bind.at(center));
        let mut made = Vec::with_capacity(rim.len());
        for (i, &p) in rim.iter().enumerate() {
            made.push(self.point(p, colors[i % colors.len()], bind.at(p)));
        }
        for (i, &from) in made.iter().enumerate() {
            self.tri(middle, from, made[(i + 1) % made.len()]);
        }
    }

    /// A box with flat faces, `half` to each side of `center`.
    pub(super) fn block(&mut self, center: V3, half: V3, color: u32, bind: Bind) {
        const FACES: [[[f32; 3]; 4]; 6] = [
            [
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0],
                [-1.0, 1.0, 1.0],
            ],
            [
                [1.0, -1.0, -1.0],
                [-1.0, -1.0, -1.0],
                [-1.0, 1.0, -1.0],
                [1.0, 1.0, -1.0],
            ],
            [
                [1.0, -1.0, 1.0],
                [1.0, -1.0, -1.0],
                [1.0, 1.0, -1.0],
                [1.0, 1.0, 1.0],
            ],
            [
                [-1.0, -1.0, -1.0],
                [-1.0, -1.0, 1.0],
                [-1.0, 1.0, 1.0],
                [-1.0, 1.0, -1.0],
            ],
            [
                [-1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, -1.0],
                [-1.0, 1.0, -1.0],
            ],
            [
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, -1.0, 1.0],
                [-1.0, -1.0, 1.0],
            ],
        ];
        for face in FACES {
            self.groups += 1;
            let corners = face.map(|q| [0, 1, 2].map(|i| center[i] + q[i] * half[i]));
            let made = self.line(&corners, color, bind);
            self.quad(made[0], made[1], made[2], made[3]);
        }
    }

    /// A closed oval with radii `r`, of `sides` round and `bands` from foot to top.
    pub(super) fn oval(
        &mut self,
        center: V3,
        r: V3,
        color: u32,
        bind: Bind,
        sides: usize,
        bands: usize,
    ) {
        let mut rings: Vec<Ring> = (1..bands)
            .map(|i| {
                let (sin, cos) = (i as f32 / bands as f32 * PI).sin_cos();
                let at = [center[0], center[1] - cos * r[1], center[2]];
                Ring::new(ring(at, r[0] * sin, r[2] * sin, sides, 2.0), color, bind)
            })
            .collect();
        let last = rings.len() - 1;
        rings[0].tip = Some([center[0], center[1] - r[1], center[2]]);
        rings[last].tip = Some([center[0], center[1] + r[1], center[2]]);
        self.loft(&rings, true);
    }

    /// Moves and repaints every point made since there were `from` of them.
    pub(super) fn reshape(&mut self, from: usize, change: impl Fn(V3, u32) -> (V3, u32)) {
        for (at, color) in self.at[from..].iter_mut().zip(&mut self.color[from..]) {
            (*at, *color) = change(*at, *color);
        }
    }

    /// Points of one part that lie at the same place share one normal.
    fn normals(&self) -> Vec<V3> {
        let key = |i: usize| {
            let [x, y, z] = self.at[i].map(|v| (v * 2e4).round() as i32);
            (self.group[i], x, y, z)
        };
        let mut sums: HashMap<(u32, i32, i32, i32), V3> = HashMap::new();
        for face in self.order.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| self.at[face[i] as usize]);
            let normal = cross(sub(b, a), sub(c, a));
            for &i in face {
                let sum = sums.entry(key(i as usize)).or_insert([0.0; 3]);
                *sum = add(*sum, normal);
            }
        }
        (0..self.at.len())
            .map(|i| {
                let sum = sums.get(&key(i)).copied().unwrap_or([0.0; 3]);
                let long = dot(sum, sum).sqrt();
                if long > 0.0 {
                    scale(sum, 1.0 / long)
                } else {
                    sum
                }
            })
            .collect()
    }

    pub(super) fn finish(self) -> Mesh {
        let normals = self.normals();
        let mut mesh = Mesh::default();
        mesh.points.reserve(self.at.len() * POINT);
        for (i, normal) in normals.into_iter().enumerate() {
            mesh.push(self.at[i], normal, self.color[i], self.joints[i]);
        }
        mesh.order = self.order;
        mesh
    }
}
