//! Paints the rows on screen, the gutter signs, the decorations, the carets and the scroll bars.

use super::gutter::gutter;
use super::view_state::{Segment, State, MATCH_LIMIT};
use super::widget::{thumbs, CodeEditor, Local};
use super::{Coverage, Decoration, RangeMark};
use crate::ui::code_layout::{
    boundaries, line_height, selection_runs, BASE_MARK, PAD_TOP, TEXT_LEFT,
};
use dawsha_editor::{editor_colors, structure, Span};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::widget::text::Span as TextSpan;
use iced::{alignment, Background, Border, Color, Pixels, Point, Rectangle, Renderer, Size};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;

/// Where the breakpoint and test column ends.
pub(super) const GLYPH_RIGHT: f32 = 22.0;
/// Where the fold chevrons start.
pub(super) const FOLD_LEFT: f32 = 68.0;
/// Rows longer than this draw only the part on screen.
const LONG_ROW: usize = 600;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

struct Shaped {
    paragraph: Paragraph,
    edges: Vec<f32>,
}

/// The shaped rows of the last redraw, so an unchanged row is not shaped again.
#[derive(Default)]
pub(super) struct Cache(RefCell<HashMap<u64, Shaped>>);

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
    size: f32,
    font: iced::Font,
    color: Color,
    align: text::Alignment,
    clip: Rectangle,
) {
    renderer.fill_text(
        iced::advanced::Text {
            content,
            bounds: Size::new(f32::INFINITY, line_height(size)),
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

fn shape(shown: &str, styles: &[(Range<usize>, Color)], ink: Color, size: f32) -> Shaped {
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
fn styles(segment: &Segment, spans: &[Span]) -> Vec<(Range<usize>, Color)> {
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
fn stretches(row: &Row, advance: f32, range: &Range<usize>, size: f32) -> Vec<(f32, f32)> {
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

fn squiggle(renderer: &mut Renderer, x: f32, width: f32, y: f32, color: Color) {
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

pub(super) fn draw<M>(
    editor: &CodeEditor<'_, M>,
    state: &State,
    local: &Local,
    renderer: &mut Renderer,
    bounds: Rectangle,
) {
    let colors = editor_colors(editor.dark);
    let p = editor.palette;
    let size = editor.font_size;
    let height = line_height(size);
    let advance = state.advance;
    let ink = rgb(colors.foreground);
    let buffer = editor.buffer;
    quad(renderer, bounds, rgb(colors.background));
    if state.rows.total() == 0 {
        return;
    }
    let text_left = bounds.x + TEXT_LEFT - state.scroll.0;
    let area = Rectangle {
        x: bounds.x + TEXT_LEFT - 2.0,
        width: (bounds.width - TEXT_LEFT + 2.0).max(0.0),
        ..bounds
    };
    let caret = buffer.position_of(editor.selections.primary().head);
    let first = state.row_at(0.0);
    let last = state.row_at(bounds.height);
    let mut cache = local.paint.0.borrow_mut();
    let mut held = std::mem::take(&mut *cache);
    let visible_cols = (bounds.width / advance.max(1.0)) as usize + 20;
    let rows: Vec<Row> = (first..=last)
        .map(|index| {
            let segment = state.segment(buffer, index);
            let line_start = buffer.line_start(segment.line).unwrap_or(0);
            let offsets = line_start + segment.start..line_start + segment.end;
            let spans = styles(&segment, state.spans(segment.line));
            let mut skipped = 0;
            let mut shown = segment.shown.clone();
            if shown.len() > LONG_ROW && shown.is_ascii() {
                skipped = ((state.scroll.0 / advance.max(1.0)) as usize).saturating_sub(10);
                shown = shown.chars().skip(skipped).take(visible_cols).collect();
            }
            let spans: Vec<(Range<usize>, Color)> = spans
                .into_iter()
                .map(|(range, color)| {
                    (
                        range.start.saturating_sub(skipped)..range.end.saturating_sub(skipped),
                        color,
                    )
                })
                .collect();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            shown.hash(&mut hasher);
            size.to_bits().hash(&mut hasher);
            ink.into_rgba8().hash(&mut hasher);
            for (range, color) in &spans {
                (range.start, range.end, color.into_rgba8()).hash(&mut hasher);
            }
            let key = hasher.finish();
            cache.entry(key).or_insert_with(|| {
                held.remove(&key)
                    .unwrap_or_else(|| shape(&shown, &spans, ink, size))
            });
            Row {
                segment,
                y: bounds.y + PAD_TOP + index as f32 * height - state.scroll.1,
                key,
                offsets,
                skipped,
            }
        })
        .collect();
    let shaped = &*cache;

    let mut ranges: Vec<RangeMark> = editor.marks.ranges.clone();
    let shown_offsets = rows.first().map_or(0, |row| row.offsets.start)
        ..rows.last().map_or(0, |row| row.offsets.end);
    if let Some((query, options)) = editor.find {
        if let Ok(matches) = state.cached_matches(buffer, query, options).as_ref() {
            let from = matches.partition_point(|found| found.end <= shown_offsets.start);
            ranges.extend(
                matches
                    .iter()
                    .skip(from)
                    .take_while(|found| found.start < shown_offsets.end)
                    .take(MATCH_LIMIT)
                    .map(|found| RangeMark {
                        range: found.clone(),
                        kind: Decoration::Find,
                        hover: None,
                    }),
            );
        }
    }
    let primary = editor.selections.primary();
    if editor.focused && primary.is_empty() {
        if let Some((a, b)) = structure::bracket_pair(buffer, primary.head) {
            for at in [a, b] {
                ranges.push(RangeMark {
                    range: at..at + 1,
                    kind: Decoration::Bracket,
                    hover: None,
                });
            }
        }
    }
    occurrences(editor, &rows, &mut ranges);

    renderer.with_layer(bounds, |renderer| {
        for row in &rows {
            let signs = editor.marks.lines.get(&row.segment.line);
            let band = Rectangle::new(Point::new(bounds.x, row.y), Size::new(bounds.width, height));
            if let Some(coverage) = signs.and_then(|signs| signs.coverage) {
                let tint = match coverage {
                    Coverage::Hit => faded(p.done, 0.12),
                    Coverage::Partial => faded(p.needs, 0.14),
                    Coverage::Miss => faded(p.err, 0.12),
                };
                quad(renderer, band, tint);
            }
            if signs.is_some_and(|signs| signs.current) {
                quad(renderer, band, faded(p.needs, 0.18));
            } else if editor.focused && row.segment.line == caret.line {
                quad(renderer, band, faded(ink, 0.04));
            }
        }
    });

    renderer.with_layer(area, |renderer| {
        for row in &rows {
            let Some(line) = shaped.get(&row.key) else {
                continue;
            };
            let at = |x: f32| text_left + x;
            for selection in editor.selections.items() {
                for (x, width) in stretches(row, advance, &selection.range(), size) {
                    let bounds = Rectangle::new(Point::new(at(x), row.y), Size::new(width, height));
                    quad(renderer, bounds, rgb(colors.selection));
                }
            }
            for mark in &ranges {
                let tint = match mark.kind {
                    Decoration::Find => faded(p.needs, 0.30),
                    Decoration::Occurrence => faded(ink, 0.12),
                    Decoration::Bracket => faded(ink, 0.10),
                    _ => continue,
                };
                for (x, width) in stretches(row, advance, &mark.range, size) {
                    let bounds = Rectangle::new(Point::new(at(x), row.y), Size::new(width, height));
                    if mark.kind == Decoration::Bracket {
                        ring(renderer, bounds, tint, faded(ink, 0.35), 2.0);
                    } else {
                        quad(renderer, bounds, tint);
                    }
                }
            }
            guides(
                renderer,
                editor,
                row,
                text_left,
                advance,
                height,
                faded(ink, 0.12),
            );
            renderer.fill_paragraph(
                &line.paragraph,
                Point::new(at(row.skipped as f32 * advance), row.y),
                ink,
                area,
            );
            for mark in &ranges {
                let color = match mark.kind {
                    Decoration::Error => p.err,
                    Decoration::Warning => p.needs,
                    Decoration::Info => p.accent,
                    _ => continue,
                };
                for (x, width) in stretches(row, advance, &mark.range, size) {
                    squiggle(renderer, at(x), width, row.y + height - 2.0, color);
                }
            }
            if state.folds.contains(&row.segment.line)
                && row.offsets.end == buffer.line_end(row.segment.line).unwrap_or(0)
            {
                let end = row.segment.shown.chars().count() as f32 * advance;
                words(
                    renderer,
                    "\u{2026}".to_string(),
                    Point::new(at(end) + 6.0, row.y),
                    size,
                    crate::ui::fonts::mono(),
                    faded(ink, 0.55),
                    text::Alignment::Left,
                    area,
                );
            }
            if editor.focused {
                for selection in editor.selections.items() {
                    let head = selection.head;
                    let ends_line = buffer.line_end(row.segment.line) == Some(row.offsets.end);
                    let here = head >= row.offsets.start
                        && (head < row.offsets.end || head == row.offsets.end && ends_line);
                    if here {
                        let x = if row.skipped > 0 {
                            (head - row.offsets.start) as f32 * advance
                        } else {
                            row.segment
                                .x(&line.edges, row.segment.start + head - row.offsets.start)
                        };
                        quad(
                            renderer,
                            Rectangle::new(Point::new(at(x) - 0.5, row.y), Size::new(1.5, height)),
                            rgb(colors.caret),
                        );
                    }
                }
            }
        }
    });

    renderer.with_layer(bounds, |renderer| {
        for row in rows.iter().filter(|row| row.segment.sub == 0) {
            let pointed = local.pointer.is_some_and(|point| point.x < TEXT_LEFT);
            gutter(
                renderer, editor, state, row, bounds, colors, caret.line, pointed,
            );
        }
        let [across, down] = thumbs(state, bounds.size());
        for thumb in [across, down].into_iter().flatten() {
            let over = local.pointer.is_some_and(|point| thumb.contains(point));
            let bounds = Rectangle {
                x: bounds.x + thumb.x,
                y: bounds.y + thumb.y,
                ..thumb
            };
            let fill = faded(ink, if over { 0.35 } else { 0.18 });
            ring(renderer, bounds, fill, Color::TRANSPARENT, 4.0);
        }
    });

    if let Some(point) = local.pointer {
        hover(renderer, editor, state, &rows, &ranges, point, bounds);
    }
}

/// Lights the other places the word under the caret stands, on the rows shown.
fn occurrences<M>(editor: &CodeEditor<'_, M>, rows: &[Row], ranges: &mut Vec<RangeMark>) {
    let primary = editor.selections.primary();
    if !editor.focused || !primary.is_empty() {
        return;
    }
    let buffer = editor.buffer;
    let Some(word) = dawsha_editor::motion::word_at(buffer, primary.head) else {
        return;
    };
    let needle: Vec<char> = buffer.slice(word.start, word.end).chars().collect();
    let is_word = dawsha_editor::motion::is_word_char;
    if needle.is_empty() || !needle.iter().all(|&ch| is_word(ch)) {
        return;
    }
    for row in rows {
        let chars: Vec<char> = buffer
            .slice(row.offsets.start, row.offsets.end)
            .chars()
            .collect();
        for (at, window) in chars.windows(needle.len()).enumerate() {
            let before = at.checked_sub(1).and_then(|i| chars.get(i));
            let after = chars.get(at + needle.len());
            if window == needle.as_slice()
                && !before.is_some_and(|&ch| is_word(ch))
                && !after.is_some_and(|&ch| is_word(ch))
            {
                let start = row.offsets.start + at;
                ranges.push(RangeMark {
                    range: start..start + needle.len(),
                    kind: Decoration::Occurrence,
                    hover: None,
                });
            }
        }
    }
}

/// A thin line at each indent stop inside a row's leading space.
fn guides<M>(
    renderer: &mut Renderer,
    editor: &CodeEditor<'_, M>,
    row: &Row,
    left: f32,
    advance: f32,
    height: f32,
    color: Color,
) {
    if row.segment.sub > 0 {
        return;
    }
    let buffer = editor.buffer;
    let indent = |line: usize| {
        buffer
            .line(line)
            .and_then(|text| structure::indent_column(&text, editor.tab))
    };
    let line = row.segment.line;
    let columns = indent(line).unwrap_or_else(|| {
        let above = (0..line).rev().take(50).find_map(indent).unwrap_or(0);
        let below = (line + 1..buffer.line_count())
            .take(50)
            .find_map(indent)
            .unwrap_or(0);
        above.min(below)
    });
    for column in (0..columns).step_by(editor.tab) {
        quad(
            renderer,
            Rectangle::new(
                Point::new(left + column as f32 * advance, row.y),
                Size::new(1.0, height),
            ),
            color,
        );
    }
}

fn hover<M>(
    renderer: &mut Renderer,
    editor: &CodeEditor<'_, M>,
    state: &State,
    rows: &[Row],
    ranges: &[RangeMark],
    point: Point,
    bounds: Rectangle,
) {
    let height = line_height(editor.font_size);
    let y = bounds.y + point.y;
    let Some(row) = rows.iter().find(|row| y >= row.y && y < row.y + height) else {
        return;
    };
    let message = if point.x < TEXT_LEFT {
        editor
            .marks
            .lines
            .get(&row.segment.line)
            .and_then(|signs| signs.agent.as_ref())
            .filter(|_| point.x >= GLYPH_RIGHT && point.x < GLYPH_RIGHT + 14.0)
            .map(|agent| agent.who.clone())
    } else {
        let row_index = state.row_at(point.y);
        let position = state.position_on(
            editor.buffer,
            row_index,
            point.x - TEXT_LEFT + state.scroll.0,
        );
        let offset = editor.buffer.offset_of(position);
        ranges
            .iter()
            .filter(|mark| mark.range.start <= offset && offset <= mark.range.end)
            .find_map(|mark| mark.hover.clone())
    };
    let Some(message) = message else {
        return;
    };
    let p = editor.palette;
    let size = 12.0;
    let width = (message.chars().count() as f32 * state.advance * size / editor.font_size + 20.0)
        .min(bounds.width - 16.0);
    let card = Rectangle::new(
        Point::new(
            (bounds.x + point.x).min(bounds.x + bounds.width - width - 8.0),
            if y + height + 28.0 > bounds.y + bounds.height {
                row.y - 28.0
            } else {
                row.y + height + 2.0
            },
        ),
        Size::new(width, 26.0),
    );
    renderer.with_layer(bounds, |renderer| {
        ring(renderer, card, p.pop, p.line, 6.0);
        words(
            renderer,
            message,
            Point::new(card.x + 10.0, card.y + 3.0),
            size,
            crate::ui::fonts::mono(),
            p.text,
            text::Alignment::Left,
            card,
        );
    });
}
