//! What is drawn around the text: the same word elsewhere, indent guides, pinned headers and the hover card.

use super::draw::{Cache, GLYPH_RIGHT};
use super::paint::{faded, quad, rgb, ring, shape, styles, words, Row};
use super::view_state::State;
use super::widget::CodeEditor;
use super::{Decoration, RangeMark};
use crate::ui::code_layout::{line_height, NUMBER_WIDTH, TEXT_LEFT};
use dawsha_editor::{structure, EditorColors};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::text::{self, Renderer as _};
use iced::{Color, Point, Rectangle, Renderer, Size};

/// Draws the headers of the blocks under the top of the screen over the text.
pub(super) fn sticky<M>(
    renderer: &mut Renderer,
    editor: &CodeEditor<'_, M>,
    state: &State,
    cache: &Cache,
    bounds: Rectangle,
    colors: EditorColors,
) {
    let held = state.sticky();
    if held.is_empty() {
        return;
    }
    let size = editor.font_size;
    let height = line_height(size);
    let ink = rgb(colors.foreground);
    let top = bounds.y + state.setup.map_or(0.0, |setup| setup.room);
    let band = Rectangle::new(
        Point::new(bounds.x, top),
        Size::new(bounds.width, held.len() as f32 * height),
    );
    renderer.with_layer(band, |renderer| {
        quad(renderer, band, rgb(colors.background));
        quad(
            renderer,
            Rectangle::new(
                Point::new(band.x, band.y + band.height - 1.0),
                Size::new(band.width, 1.0),
            ),
            editor.palette.line,
        );
    });
    let area = Rectangle {
        x: bounds.x + TEXT_LEFT - 2.0,
        width: (bounds.width - TEXT_LEFT + 2.0).max(0.0),
        ..band
    };
    let mut cache = cache.0.borrow_mut();
    for (at, &line) in held.iter().enumerate() {
        let y = top + at as f32 * height;
        renderer.with_layer(band, |renderer| {
            let number = (line + 1).to_string();
            let left = NUMBER_WIDTH - number.len() as f32 * state.advance;
            words(
                renderer,
                number,
                Point::new(bounds.x + left, y),
                size,
                crate::ui::fonts::mono(),
                faded(rgb(colors.gutter), 0.55),
                text::Alignment::Left,
                band,
            );
        });
        let segment = state.segment(editor.buffer, state.rows.row_of(line));
        let spans = styles(&segment, state.spans(line));
        let shaped = cache
            .entry(at as u64)
            .or_insert_with(|| shape(&segment.shown, &spans, ink, size));
        *shaped = shape(&segment.shown, &spans, ink, size);
        renderer.with_layer(area, |renderer| {
            renderer.fill_paragraph(
                &shaped.paragraph,
                Point::new(bounds.x + TEXT_LEFT - state.scroll.0, y),
                ink,
                area,
            );
        });
    }
}

/// Lights the other places the word under the caret stands, on the rows shown.
pub(super) fn occurrences<M>(
    editor: &CodeEditor<'_, M>,
    rows: &[Row],
    ranges: &mut Vec<RangeMark>,
) {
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
pub(super) fn guides<M>(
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

pub(super) fn hover<M>(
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
