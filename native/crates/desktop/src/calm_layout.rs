//! Calm focus (Electron's `gridStyle: focus`): one large session on the left, the others stacked
//! in a column beside it.

use crate::layout::Rect;
use crate::splits::{equal, keep_usable, resolve, Split};

/// The large session's share of the width, Electron's default split.
pub const LARGE: f32 = 0.57;

/// The places of `n` sessions with number `large` in the large spot, or None when a session
/// would be narrower than `min_w` or a side session shorter than `min_h`, so equal tiles serve.
pub fn calm(
    n: usize,
    large: usize,
    area: Rect,
    gap: f32,
    min_w: f32,
    min_h: f32,
    saved: &Split,
) -> Option<Vec<Rect>> {
    if n < 2 {
        return None;
    }
    let large = large.min(n - 1);
    let width = area.w - gap;
    let siblings = n - 1;
    let tall = area.h - gap * (siblings as f32 - 1.0);
    if width * (1.0 - LARGE) < min_w || tall / (siblings as f32) < min_h {
        return None;
    }
    let shares = shares(siblings, saved, width, tall, min_w, min_h);
    let (left, right) = (width * shares.cols[0], width * shares.cols[1]);
    let mut nth = 0;
    let mut y = area.y;
    Some(
        (0..n)
            .map(|i| {
                if i == large {
                    return Rect { w: left, ..area };
                }
                let h = tall * shares.rows[nth];
                let rect = Rect {
                    x: area.x + left + gap,
                    y,
                    w: right,
                    h,
                };
                nth += 1;
                y += h + gap;
                rect
            })
            .collect(),
    )
}

/// The large and side shares and the side column's rows, as saved or as Electron opens them.
pub fn shares(
    siblings: usize,
    saved: &Split,
    width: f32,
    height: f32,
    min_w: f32,
    min_h: f32,
) -> Split {
    let cols = resolve(&saved.cols, vec![LARGE, 1.0 - LARGE]);
    let rows = resolve(&saved.rows, equal(siblings));
    Split {
        cols: keep_usable(&cols, width, min_w),
        rows: keep_usable(&rows, height, min_h),
    }
}
