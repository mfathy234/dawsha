//! Calm focus (Electron's `gridStyle: focus`): one large session on the left, the others stacked
//! in a column beside it.

use crate::layout::Rect;

/// The large session's share of the width, Electron's default split.
const LARGE: f32 = 0.57;

/// The places of `n` sessions with number `large` in the large spot, or None when a session
/// would be narrower than `min_w` or a side session shorter than `min_h`, so equal tiles serve.
pub fn calm(
    n: usize,
    large: usize,
    area: Rect,
    gap: f32,
    min_w: f32,
    min_h: f32,
) -> Option<Vec<Rect>> {
    if n < 2 {
        return None;
    }
    let large = large.min(n - 1);
    let width = area.w - gap;
    let (left, right) = (width * LARGE, width * (1.0 - LARGE));
    let siblings = (n - 1) as f32;
    let height = (area.h - gap * (siblings - 1.0)) / siblings;
    if right < min_w || height < min_h {
        return None;
    }
    let mut nth = 0.0;
    Some(
        (0..n)
            .map(|i| {
                if i == large {
                    return Rect { w: left, ..area };
                }
                let y = area.y + nth * (height + gap);
                nth += 1.0;
                Rect {
                    x: area.x + left + gap,
                    y,
                    w: right,
                    h: height,
                }
            })
            .collect(),
    )
}
