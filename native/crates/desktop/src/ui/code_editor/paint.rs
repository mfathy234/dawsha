//! The small strokes the editor is painted with, and how a row's text is shaped.

use super::view_state::Segment;
use crate::ui::code_layout::{boundaries, line_height, selection_runs, BASE_MARK};
use dawsha_editor::Span;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::widget::text::Span as TextSpan;
use iced::{alignment, Background, Border, Color, Pixels, Point, Rectangle, Renderer, Size};
use std::ops::Range;

pub(super) type Paragraph = <Renderer as text::Renderer>::Paragraph;

pub(super) struct Shaped {
    pub(super) paragraph: Paragraph,
    pub(super) edges: Vec<f32>,
}

pub(super) fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

pub(super) fn faded(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

pub(super) fn quad(renderer: &mut Renderer, bounds: Rectangle, fill: Color) {
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            ..renderer::Quad::default()
        },
        Background::Color(fill),
    );
}

pub(super) fn ring(
    renderer: &mut Renderer,
    bounds: Rectangle,
    fill: Color,
    edge: Color,
    radius: f32,
) {
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            border: Border {
                color: edge,
                width: 1.0,
                radius: radius.into(),
            },
            ..renderer::Quad::default()
        },
        Background::Color(fill),
    );
}

pub(super) fn words(
    renderer: &mut Renderer,
    content: String,
    at: Point,
    (size, font): (f32, iced::Font),
    color: Color,
    align: text::Alignment,
    clip: Rectangle,
) {
    renderer.fill_text(
        iced::advanced::Text {
            content,
            bounds: Size::new(clip.width, line_height(size)),
            size: Pixels(size),
            line_height: text::LineHeight::Absolute(Pixels(line_height(size))),
            font,
            align_x: align,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        },
        at,
        color,
        clip,
    );
}

pub(super) fn shape(
    shown: &str,
    styles: &[(Range<usize>, Color)],
    ink: Color,
    size: f32,
) -> Shaped {
    let chars: Vec<char> = shown.chars().collect();
    let piece = |range: Range<usize>, color: Color| -> TextSpan<'static, ()> {
        TextSpan::new(
            chars
                .get(range)
                .unwrap_or_default()
                .iter()
                .collect::<String>(),
        )
        .color(color)
    };
    let mut spans: Vec<TextSpan<'static, ()>> =
        vec![TextSpan::new(BASE_MARK.to_string()).color(ink)];
    let mut at = 0;
    for (range, color) in styles {
        let start = range.start.clamp(at, chars.len());
        let end = range.end.clamp(start, chars.len());
        if start > at {
            spans.push(piece(at..start, ink));
        }
        if end > start {
            spans.push(piece(start..end, *color));
        }
        at = end;
    }
    if at < chars.len() {
        spans.push(piece(at..chars.len(), ink));
    }
    let paragraph = Paragraph::with_spans(iced::advanced::Text {
        content: spans.as_slice(),
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::Absolute(Pixels(line_height(size))),
        font: crate::ui::fonts::mono(),
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    });
    Shaped {
        paragraph,
        edges: boundaries(shown, size),
    }
}

/// The syntax colours of a row, in the columns of what it shows.
pub(super) fn styles(segment: &Segment, spans: &[Span]) -> Vec<(Range<usize>, Color)> {
    spans
        .iter()
        .filter(|span| span.end > segment.start && span.start < segment.end)
        .map(|span| {
            let shown = |column: usize| {
                let at = column.clamp(segment.start, segment.end) - segment.start;
                segment.map.get(at).copied().unwrap_or(0)
            };
            (shown(span.start)..shown(span.end), rgb(span.color))
        })
        .collect()
}

pub(super) struct Row {
    pub(super) segment: Segment,
    pub(super) y: f32,
    pub(super) key: u64,
    /// The characters of the line this row holds, as offsets.
    pub(super) offsets: Range<usize>,
    /// Columns of `shown` skipped because they are left of the screen.
    pub(super) skipped: usize,
}

/// The filled stretches of a row behind the offsets `range`, from the text's left edge.
pub(super) fn stretches(
    row: &Row,
    advance: f32,
    range: &Range<usize>,
    size: f32,
) -> Vec<(f32, f32)> {
    let start = range.start.max(row.offsets.start);
    let end = range.end.min(row.offsets.end);
    if start >= end {
        return Vec::new();
    }
    let shown = |offset: usize| {
        let at = offset - row.offsets.start;
        row.segment.map.get(at).copied().unwrap_or(0)
    };
    let (from, to) = (shown(start), shown(end));
    if row.skipped > 0 || row.segment.shown.is_ascii() {
        let x = |column: usize| column as f32 * advance;
        return vec![(x(from), x(to) - x(from))];
    }
    selection_runs(&row.segment.shown, from, to, size)
}

pub(super) fn squiggle(renderer: &mut Renderer, x: f32, width: f32, y: f32, color: Color) {
    let mut at = 0.0;
    let mut step = 0;
    while at < width {
        let lift = if step % 2 == 0 { 0.0 } else { 1.5 };
        quad(
            renderer,
            Rectangle::new(
                Point::new(x + at, y - lift),
                Size::new(3.0_f32.min(width - at), 1.2),
            ),
            color,
        );
        at += 3.0;
        step += 1;
    }
}
