//! Paints the rows on screen, the gutter signs, the decorations, the carets and the scroll bars.

use super::around::{guides, hover, occurrences, sticky};
use super::gutter::gutter;
use super::paint::{
    faded, quad, rgb, ring, shape, squiggle, stretches, styles, words, Row, Shaped,
};
use super::view_state::{State, MATCH_LIMIT};
use super::widget::{thumbs, CodeEditor, Local, EMBED_INSET};
use super::{Coverage, Decoration, RangeMark};
use crate::ui::code_layout::{line_height, PAD_TOP, TEXT_LEFT};
use dawsha_editor::{editor_colors, structure};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::text::{self, Renderer as _};
use iced::{Color, Point, Rectangle, Renderer, Size};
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

/// The shaped rows of the last redraw, so an unchanged row is not shaped again.
#[derive(Default)]
pub(super) struct Cache(pub(super) RefCell<HashMap<u64, Shaped>>);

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
    if !editor.embedded {
        quad(renderer, bounds, rgb(colors.background));
    }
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
    let mut tinted: Vec<(Range<usize>, Color)> = Vec::new();
    let rows: Vec<Row> = (first..=last)
        .map(|index| {
            let segment = state.segment(buffer, index);
            let line_start = buffer.line_start(segment.line).unwrap_or(0);
            let offsets = line_start + segment.start..line_start + segment.end;
            let mut spans = styles(&segment, state.spans(segment.line));
            if let Some(known) = editor.variables {
                for (range, defined) in variable_ranges(&segment.shown, known) {
                    let color = if defined { p.done } else { p.err };
                    paint_over(&mut spans, range.clone(), color);
                    tinted.push((
                        offsets.start + range.start..offsets.start + range.end,
                        faded(color, 0.12),
                    ));
                }
            }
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
                y: bounds.y + state.top() + index as f32 * height - state.scroll.1,
                key,
                offsets,
                skipped,
            }
        })
        .collect();
    let shaped = &*cache;

    let mut rows = rows;
    let lane = state.lane();
    if lane > 0.0 {
        // A line the bar would cut in half is left out, so the last one shown is whole.
        let floor = bounds.y + bounds.height - lane;
        rows.retain(|row| row.y + height <= floor);
    }

    let shown_offsets = rows.first().map_or(0, |row| row.offsets.start)
        ..rows.last().map_or(0, |row| row.offsets.end);
    let mut ranges: Vec<RangeMark> = editor
        .marks
        .ranges
        .iter()
        .filter(|mark| {
            mark.range.start <= shown_offsets.end && mark.range.end >= shown_offsets.start
        })
        .cloned()
        .collect();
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
            let inset = if editor.embedded { EMBED_INSET } else { 0.0 };
            let band = Rectangle::new(
                Point::new(bounds.x + inset, row.y),
                Size::new(bounds.width - inset, height),
            );
            if let Some(coverage) = editor.marks.coverage.get(&row.segment.line).copied() {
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
            for (range, tint) in &tinted {
                for (x, width) in stretches(row, advance, range, size) {
                    let bounds = Rectangle::new(Point::new(at(x), row.y), Size::new(width, height));
                    quad(renderer, bounds, *tint);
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
                    (size, crate::ui::fonts::mono()),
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

    drop(cache);
    sticky(renderer, editor, state, &local.sticky, bounds, colors);

    renderer.with_layer(bounds, |renderer| {
        let under = state.sticky().len() as f32 * height + state.top() - PAD_TOP;
        for row in rows
            .iter()
            .filter(|row| row.segment.sub == 0 && row.y - bounds.y + 1.0 >= under)
        {
            let pointed = local.pointer.is_some_and(|point| point.x < TEXT_LEFT);
            gutter(
                renderer,
                editor,
                state,
                row,
                bounds,
                colors,
                (caret.line, pointed),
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

/// Each `{{name}}` of a row, in its characters, and whether the name is defined.
fn variable_ranges(shown: &str, known: &[String]) -> Vec<(Range<usize>, bool)> {
    if !shown.contains("{{") {
        return Vec::new();
    }
    let mut at = 0;
    crate::ui::http_field::variable_parts(shown, known)
        .into_iter()
        .filter_map(|(text, variable)| {
            let start = at;
            at += text.chars().count();
            let built_in = text.trim_start_matches('{').trim_start().starts_with('$');
            variable.map(|defined| (start..at, defined || built_in))
        })
        .collect()
}

/// Gives `range` one colour, cutting the syntax spans around it.
fn paint_over(spans: &mut Vec<(Range<usize>, Color)>, range: Range<usize>, color: Color) {
    let mut cut = Vec::with_capacity(spans.len() + 2);
    for (span, held) in spans.drain(..) {
        if span.start < range.start {
            cut.push((span.start..span.end.min(range.start), held));
        }
        if span.end > range.end {
            cut.push((span.start.max(range.end)..span.end, held));
        }
    }
    cut.push((range, color));
    cut.sort_by_key(|(range, _)| range.start);
    *spans = cut;
}
