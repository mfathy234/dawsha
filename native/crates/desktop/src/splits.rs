//! The sizes of the grid's columns and rows as shares of the whole, kept per layout shape
//! (Electron's `shared/splits.ts`).

/// How far one arrow press moves a gutter.
pub const STEP: f32 = 24.0;
/// The most layout shapes remembered.
pub const MAX_SHAPES: usize = 24;

/// Which way a gutter moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Cols,
    Rows,
}

/// The shares of one shape.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Split {
    pub cols: Vec<f32>,
    pub rows: Vec<f32>,
}

impl Split {
    pub fn axis(&self, axis: Axis) -> &[f32] {
        match axis {
            Axis::Cols => &self.cols,
            Axis::Rows => &self.rows,
        }
    }

    pub fn with(&self, axis: Axis, sizes: Vec<f32>) -> Split {
        let mut next = self.clone();
        match axis {
            Axis::Cols => next.cols = sizes,
            Axis::Rows => next.rows = sizes,
        }
        next
    }
}

pub fn equal(count: usize) -> Vec<f32> {
    let count = count.max(1);
    vec![1.0 / count as f32; count]
}

/// The name of a shape; "b" marks the ones whose first column is one tall pane.
pub fn shape_key(cols: usize, rows: usize, variant: &str) -> String {
    format!("{cols}x{rows}{variant}")
}

/// `saved` when it fits `count` tracks, scaled to a whole, else `fallback`.
pub fn resolve(saved: &[f32], fallback: Vec<f32>) -> Vec<f32> {
    let total: f32 = saved.iter().sum();
    let sound = saved.len() == fallback.len() && saved.iter().all(|s| s.is_finite() && *s > 0.0);
    if sound && total > 0.0 {
        saved.iter().map(|s| s / total).collect()
    } else {
        fallback
    }
}

/// Moves the boundary after track `boundary` by `delta` pixels of `total`, leaving both
/// neighbours at least `min` pixels, or half of what they share when that is less.
pub fn apply_delta(sizes: &[f32], boundary: usize, delta: f32, total: f32, min: f32) -> Vec<f32> {
    let mut next = sizes.to_vec();
    if boundary + 1 >= sizes.len() || total <= 0.0 || !delta.is_finite() {
        return next;
    }
    let pair = sizes[boundary] + sizes[boundary + 1];
    let floor = (min / total).min(pair / 2.0);
    let first = (sizes[boundary] + delta / total).clamp(floor, pair - floor);
    next[boundary] = first;
    next[boundary + 1] = pair - first;
    next
}

/// Lifts every track below `min` pixels of `total` up to it, taking from the others. Sizes saved
/// in a bigger window stay usable in a smaller one.
pub fn keep_usable(sizes: &[f32], total: f32, min: f32) -> Vec<f32> {
    let count = sizes.len();
    if count == 0 || total <= 0.0 {
        return sizes.to_vec();
    }
    let floor = (min / total).min(1.0 / count as f32);
    let spare: f32 = sizes.iter().map(|s| (s - floor).max(0.0)).sum();
    let room = 1.0 - floor * count as f32;
    if spare <= 0.0 {
        return equal(count);
    }
    if sizes.iter().all(|s| *s >= floor) {
        return sizes.to_vec();
    }
    sizes
        .iter()
        .map(|s| floor + (s - floor).max(0.0) * room / spare)
        .collect()
}
