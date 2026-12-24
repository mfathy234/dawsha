//! Layout utilities for tiling panes and calculating terminal cell counts.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Tiles n panes into a given area with a specified gap between them.
pub fn grid(n: usize, area: Rect, gap: f32) -> Vec<Rect> {
    grid_min(n, area, gap, 0.0)
}

/// Like [`grid`], but picks the column count from 1 up to the square layout that keeps panes
/// closest to `min_w` x `min_h`: for each count it takes the worse of the width and height ratios
/// and keeps the count where that is best. With no minimums it is the square layout.
pub fn grid_min(n: usize, area: Rect, gap: f32, min_w: f32) -> Vec<Rect> {
    grid_fit(n, area, gap, min_w, 0.0)
}

/// [`grid_min`] with a minimum height as well.
pub fn grid_fit(n: usize, area: Rect, gap: f32, min_w: f32, min_h: f32) -> Vec<Rect> {
    if n == 0 {
        return Vec::new();
    }
    let square = (n as f32).sqrt().ceil() as usize;
    let cols = if min_w <= 0.0 && min_h <= 0.0 {
        square
    } else {
        best_columns(n, area, gap, min_w, min_h, square)
    };
    tile(n, area, gap, cols)
}

fn best_columns(n: usize, area: Rect, gap: f32, min_w: f32, min_h: f32, square: usize) -> usize {
    let ratio = |size: f32, min: f32| if min > 0.0 { size / min } else { f32::INFINITY };
    let score = |cols: usize| {
        let rows = n.div_ceil(cols);
        let w = (area.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = (area.h - gap * (rows as f32 - 1.0)) / rows as f32;
        ratio(w, min_w).min(ratio(h, min_h)).min(1.0)
    };
    // Ties go to more columns (the square layout), so roomy windows keep their usual grid.
    (1..=square)
        .rev()
        .fold((square, f32::MIN), |(best, best_score), cols| {
            let s = score(cols);
            if s > best_score + f32::EPSILON {
                (cols, s)
            } else {
                (best, best_score)
            }
        })
        .0
}

fn tile(n: usize, area: Rect, gap: f32, cols: usize) -> Vec<Rect> {
    let rows = ((n as f32 / cols as f32).ceil()) as usize;
    let h = (area.h - gap * (rows as f32 - 1.0)) / rows as f32;

    let mut panes = Vec::with_capacity(n);
    for r in 0..rows {
        let k = if r == rows - 1 {
            n - cols * (rows - 1)
        } else {
            cols
        };

        let w = (area.w - gap * (k as f32 - 1.0)) / k as f32;
        for i in 0..k {
            panes.push(Rect {
                x: area.x + i as f32 * (w + gap),
                y: area.y + r as f32 * (h + gap),
                w,
                h,
            });
        }
    }
    panes
}

/// Calculates the number of character cells that fit in a pane given cell dimensions and padding.
pub fn term_size(pane: Rect, cell_w: f32, cell_h: f32, padding: f32) -> (u16, u16) {
    let usable_w = pane.w - 2.0 * padding;
    let usable_h = pane.h - 2.0 * padding;

    let mut cols = if cell_w <= 0.0 || usable_w <= 0.0 {
        1.0
    } else {
        (usable_w / cell_w).floor()
    };
    if cols < 1.0 {
        cols = 1.0;
    } else if cols > u16::MAX as f32 {
        cols = u16::MAX as f32;
    }

    let mut rows = if cell_h <= 0.0 || usable_h <= 0.0 {
        1.0
    } else {
        (usable_h / cell_h).floor()
    };
    if rows < 1.0 {
        rows = 1.0;
    } else if rows > u16::MAX as f32 {
        rows = u16::MAX as f32;
    }

    (cols as u16, rows as u16)
}
