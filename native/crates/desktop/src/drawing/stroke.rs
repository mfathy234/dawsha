//! The geometry of a pen line and an arrow, shared by the sheet and the exported picture.

use super::model::Pt;

/// Screen pixels between two kept points of a pen line.
pub const STEP: f32 = 1.6;

/// Whether `next` is far enough from `last` to be kept, at `scale` screen pixels per sheet unit.
pub fn keeps(last: Pt, next: Pt, scale: f32) -> bool {
    (next[0] - last[0]).hypot(next[1] - last[1]) * scale >= STEP
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Quad { control: Pt, end: Pt },
    Line { end: Pt },
}

/// The curve after the first point: through the midpoints, so no corner shows.
pub fn smooth(points: &[Pt]) -> impl Iterator<Item = Seg> + '_ {
    let curves = points.windows(2).skip(1).map(|pair| Seg::Quad {
        control: pair[0],
        end: [
            (pair[0][0] + pair[1][0]) / 2.0,
            (pair[0][1] + pair[1][1]) / 2.0,
        ],
    });
    let last = (points.len() > 1).then(|| points.last()).flatten();
    curves.chain(last.map(|end| Seg::Line { end: *end }))
}

/// The two barbs of an arrow ending at `b`.
pub fn barbs(a: Pt, b: Pt, width: f32) -> [Pt; 2] {
    let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
    let length = 9.0 + width * 1.5;
    [-0.45_f32, 0.45].map(|side| {
        [
            b[0] - length * (angle + side).cos(),
            b[1] - length * (angle + side).sin(),
        ]
    })
}
