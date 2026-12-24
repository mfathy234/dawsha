//! Where the letters of a drawn block stand, in both writing directions.

use super::select_text::State;
use crate::chat_select::boundary;
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::Paragraph as _;
use iced::{Point, Rectangle, Size};

impl<M: Clone + 'static> State<M> {
    /// The link under a point of this block.
    pub fn link(&self, point: Point) -> Option<M> {
        let span = self.paragraph.hit_span(point)?;
        self.spans.get(span)?.link.clone()
    }

    /// The byte of the text nearest to a point of this block, in logical order.
    pub fn index(&self, point: Point) -> usize {
        let starts = line_starts(&self.text);
        let runs: Vec<_> = self.paragraph.buffer().layout_runs().collect();
        let Some(run) = runs
            .iter()
            .find(|run| point.y < run.line_top + run.line_height)
            .or_else(|| runs.last())
        else {
            return 0;
        };
        let distance = |x: f32, w: f32| (x - point.x).max(point.x - x - w).max(0.0);
        let Some(glyph) = run
            .glyphs
            .iter()
            .min_by(|a, b| distance(a.x, a.w).total_cmp(&distance(b.x, b.w)))
        else {
            return starts.get(run.line_i).copied().unwrap_or(0);
        };
        let cluster = &run.text[glyph.start..glyph.end];
        let mut across = ((point.x - glyph.x) / glyph.w.max(1.0)).clamp(0.0, 1.0);
        if glyph.level.is_rtl() {
            across = 1.0 - across;
        }
        let count = cluster.chars().count();
        // A small whole number of letters in one shape.
        let nth = (across * count as f32).round() as usize;
        let within = cluster
            .char_indices()
            .nth(nth)
            .map_or(cluster.len(), |(at, _)| at);
        let start = starts.get(run.line_i).copied().unwrap_or(0);
        boundary(&self.text, start + glyph.start + within)
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

/// The boxes over the glyphs of these bytes: one per stretch of letters side by side, so a line that mixes both
/// directions lights exactly the letters taken.
pub(super) fn selected_rects(
    paragraph: &Paragraph,
    text: &str,
    from: usize,
    to: usize,
) -> Vec<Rectangle> {
    let starts = line_starts(text);
    let mut out = Vec::new();
    for run in paragraph.buffer().layout_runs() {
        let start = starts.get(run.line_i).copied().unwrap_or(0);
        let mut spans: Vec<(f32, f32)> = run
            .glyphs
            .iter()
            .filter(|glyph| start + glyph.start < to && start + glyph.end > from)
            .map(|glyph| (glyph.x, glyph.x + glyph.w))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f32, f32)> = Vec::new();
        for (left, right) in spans {
            match joined.last_mut() {
                Some(last) if left <= last.1 + 0.5 => last.1 = last.1.max(right),
                _ => joined.push((left, right)),
            }
        }
        out.extend(joined.into_iter().map(|(left, right)| {
            Rectangle::new(
                Point::new(left, run.line_top),
                Size::new(right - left, run.line_height),
            )
        }));
    }
    out
}
