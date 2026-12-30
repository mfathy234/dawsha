//! What a drawing is made of. Sheet units, pure; every change returns a new value.

use crate::ui::{typo, Role};
use serde::{Deserialize, Serialize};

pub const ITEMS_MAX: usize = 5_000;
pub const STROKE_POINTS_MAX: usize = 4_000;
pub const POINTS_MAX: usize = 200_000;
pub const WORDS_MAX: usize = 200;
pub const NAME_MAX: usize = 80;
pub const UNDO_MAX: usize = 200;
/// The furthest a point may be from the sheet's origin.
pub const REACH: f32 = 100_000.0;
pub const WORDS_SIZE: f32 = 18.0;

pub type Pt = [f32; 2];

/// A colour by its role, so a drawing follows the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ink {
    #[default]
    Ink,
    Red,
    Blue,
    Amber,
}

impl Ink {
    pub const ALL: [Self; 4] = [Self::Ink, Self::Red, Self::Blue, Self::Amber];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    #[default]
    Thin,
    Thick,
}

impl Weight {
    pub fn width(self) -> f32 {
        match self {
            Self::Thin => 2.0,
            Self::Thick => 5.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Shape {
    Stroke { p: Vec<Pt> },
    Line { a: Pt, b: Pt },
    Arrow { a: Pt, b: Pt },
    Box { a: Pt, b: Pt },
    Words { at: Pt, s: String },
}

/// One thing on the sheet, as it is written to the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub c: Ink,
    pub w: Weight,
    #[serde(flatten)]
    pub shape: Shape,
}

impl Mark {
    pub fn points(&self) -> usize {
        match &self.shape {
            Shape::Stroke { p } => p.len(),
            _ => 0,
        }
    }

    /// Whether every number is on the sheet and every list within its cap.
    pub fn valid(&self) -> bool {
        let on = |p: &Pt| p.iter().all(|v| v.is_finite() && v.abs() <= REACH);
        match &self.shape {
            Shape::Stroke { p } => (1..=STROKE_POINTS_MAX).contains(&p.len()) && p.iter().all(on),
            Shape::Line { a, b } | Shape::Arrow { a, b } | Shape::Box { a, b } => on(a) && on(b),
            Shape::Words { at, s } => {
                on(at)
                    && !s.is_empty()
                    && s.chars().count() <= WORDS_MAX
                    && !s.chars().any(char::is_control)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn spanning(a: Pt, b: Pt) -> Self {
        Self {
            x0: a[0].min(b[0]),
            y0: a[1].min(b[1]),
            x1: a[0].max(b[0]),
            y1: a[1].max(b[1]),
        }
    }

    pub fn joined(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    pub fn grown(self, by: f32) -> Self {
        Self {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
        }
    }

    pub fn holds(self, p: Pt) -> bool {
        p[0] >= self.x0 && p[0] <= self.x1 && p[1] >= self.y0 && p[1] <= self.y1
    }

    pub fn width(self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(self) -> f32 {
        self.y1 - self.y0
    }
}

/// A [`Mark`] with the box around it, measured once.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    mark: Mark,
    bounds: Rect,
}

impl Item {
    pub fn new(mark: Mark) -> Self {
        let bounds = bounds_of(&mark.shape);
        Self { mark, bounds }
    }

    pub fn mark(&self) -> &Mark {
        &self.mark
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Whether a press at `p` takes this item: its line, or for words the whole box.
    pub fn hit(&self, p: Pt, tolerance: f32) -> bool {
        let reach = tolerance + self.mark.w.width() / 2.0;
        if !self.bounds.grown(reach).holds(p) {
            return false;
        }
        match &self.mark.shape {
            Shape::Stroke { p: points } => match points.as_slice() {
                [only] => distance(p, *only, *only) <= reach,
                _ => points.windows(2).any(|s| distance(p, s[0], s[1]) <= reach),
            },
            Shape::Line { a, b } | Shape::Arrow { a, b } => distance(p, *a, *b) <= reach,
            Shape::Box { a, b } => {
                let [x0, y0] = *a;
                let [x1, y1] = *b;
                [
                    ([x0, y0], [x1, y0]),
                    ([x1, y0], [x1, y1]),
                    ([x1, y1], [x0, y1]),
                    ([x0, y1], [x0, y0]),
                ]
                .iter()
                .any(|(from, to)| distance(p, *from, *to) <= reach)
            }
            Shape::Words { .. } => true,
        }
    }

    pub fn moved(&self, dx: f32, dy: f32) -> Self {
        let to = |p: Pt| {
            [
                (p[0] + dx).clamp(-REACH, REACH),
                (p[1] + dy).clamp(-REACH, REACH),
            ]
        };
        let shape = match &self.mark.shape {
            Shape::Stroke { p } => Shape::Stroke {
                p: p.iter().map(|p| to(*p)).collect(),
            },
            Shape::Line { a, b } => Shape::Line {
                a: to(*a),
                b: to(*b),
            },
            Shape::Arrow { a, b } => Shape::Arrow {
                a: to(*a),
                b: to(*b),
            },
            Shape::Box { a, b } => Shape::Box {
                a: to(*a),
                b: to(*b),
            },
            Shape::Words { at, s } => Shape::Words {
                at: to(*at),
                s: s.clone(),
            },
        };
        Self::new(Mark {
            shape,
            ..self.mark.clone()
        })
    }
}

fn bounds_of(shape: &Shape) -> Rect {
    match shape {
        Shape::Stroke { p } => {
            let start = p.first().copied().unwrap_or_default();
            p.iter().fold(Rect::spanning(start, start), |r, p| {
                r.joined(Rect::spanning(*p, *p))
            })
        }
        Shape::Line { a, b } | Shape::Arrow { a, b } | Shape::Box { a, b } => {
            Rect::spanning(*a, *b)
        }
        // `at` is the left end of the baseline.
        Shape::Words { at, s } => Rect {
            x0: at[0],
            y0: at[1] - WORDS_SIZE,
            x1: at[0] + words_width(s),
            y1: at[1] + 5.0,
        },
    }
}

fn words_width(words: &str) -> f32 {
    let (size, ..) = Role::Body.metrics();
    typo::text_width(words, Role::Body, Some(crate::ui::fonts::printed())) * WORDS_SIZE / size
}

/// How far `p` is from the segment `a` to `b`.
pub fn distance(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
