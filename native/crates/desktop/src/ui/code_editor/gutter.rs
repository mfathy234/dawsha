//! The column beside the text: numbers, breakpoints, test, agent and change marks, fold arrows.

use super::draw::{FOLD_LEFT, GLYPH_RIGHT};
use super::paint::{faded, quad, rgb, ring, words, Row};
use super::view_state::State;
use super::widget::CodeEditor;
use super::{Breakpoint, Change, LineMarks, TestMark};
use crate::ui::code_layout::{line_height, NUMBER_WIDTH};
use dawsha_editor::{structure, EditorColors};
use iced::advanced::text;
use iced::{Color, Point, Rectangle, Renderer, Size};

pub(super) fn gutter<M>(
    renderer: &mut Renderer,
    editor: &CodeEditor<'_, M>,
    state: &State,
    row: &Row,
    bounds: Rectangle,
    colors: EditorColors,
    (caret_line, pointed): (usize, bool),
) {
    let p = editor.palette;
    let size = editor.font_size;
    let height = line_height(size);
    let line = row.segment.line;
    let active = editor.focused && line == caret_line;
    let font = crate::ui::glyph_fonts::settled(iced::Font {
        weight: if active {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Normal
        },
        ..crate::ui::fonts::mono()
    });
    let ink = if active {
        rgb(colors.gutter_active)
    } else {
        faded(rgb(colors.gutter), 0.55)
    };
    let number = (line + 1).to_string();
    let left = NUMBER_WIDTH - number.len() as f32 * state.advance;
    // The software renderer does not clip a short text to its bounds, so a number mostly cut off is left out.
    let cut = height / 4.0;
    let shown = row.y >= bounds.y - cut && row.y + height <= bounds.y + bounds.height + cut;
    words(
        renderer,
        if shown { number } else { String::new() },
        Point::new(bounds.x + left, row.y),
        (size, font),
        ink,
        text::Alignment::Left,
        bounds,
    );
    let dot = |x: f32, side: f32| {
        Rectangle::new(
            Point::new(bounds.x + x, row.y + (height - side) / 2.0),
            Size::new(side, side),
        )
    };
    let empty = LineMarks::default();
    let signs = editor.marks.lines.get(&line).unwrap_or(&empty);
    if let Some(test) = signs.test {
        let (fill, edge) = match test {
            TestMark::NotRun => (Color::TRANSPARENT, p.text3),
            TestMark::Running => (p.working, p.working),
            TestMark::Passed => (p.done, p.done),
            TestMark::Failed => (p.err, p.err),
            TestMark::Skipped => (p.text3, p.text3),
        };
        ring(renderer, dot(7.0, 9.0), fill, edge, 4.5);
    }
    if let Some(breakpoint) = signs.breakpoint {
        let x = if signs.test.is_some() { 1.0 } else { 7.0 };
        let side = if signs.test.is_some() { 6.0 } else { 9.0 };
        let (fill, edge) = match breakpoint {
            Breakpoint::Off => (Color::TRANSPARENT, p.text3),
            _ => (p.err, p.err),
        };
        ring(renderer, dot(x, side), fill, edge, side / 2.0);
        if breakpoint == Breakpoint::Conditional {
            quad(
                renderer,
                dot(x + side / 2.0 - 1.0, 2.0),
                rgb(colors.background),
            );
        }
    }
    if signs.current {
        for step in 0..5 {
            let step = step as f32;
            quad(
                renderer,
                Rectangle::new(
                    Point::new(
                        bounds.x + 9.0 + step * 1.5,
                        row.y + height / 2.0 - 4.0 + step,
                    ),
                    Size::new(1.5, (8.0 - step * 2.0).max(1.0)),
                ),
                p.needs,
            );
        }
    }
    if let Some(agent) = &signs.agent {
        words(
            renderer,
            agent.letter.clone(),
            Point::new(bounds.x + GLYPH_RIGHT + 2.0, row.y + 2.0),
            ((size - 3.0).max(9.0), crate::ui::fonts::mono()),
            p.text3,
            text::Alignment::Left,
            bounds,
        );
    }
    if let Some(change) = signs.change {
        let x = bounds.x + NUMBER_WIDTH + 4.0;
        match change {
            Change::Added | Change::Edited => {
                let color = if change == Change::Added {
                    p.done
                } else {
                    p.working
                };
                let rows = state.rows.row_of(line + 1) - state.rows.row_of(line);
                quad(
                    renderer,
                    Rectangle::new(
                        Point::new(x, row.y),
                        Size::new(3.0, height * rows.max(1) as f32),
                    ),
                    color,
                );
            }
            Change::Removed => quad(
                renderer,
                Rectangle::new(Point::new(x, row.y - 2.0), Size::new(7.0, 4.0)),
                p.err,
            ),
        }
    }
    let folded = state.folds.contains(&line);
    if (folded || pointed) && structure::foldable(editor.buffer, line, editor.tab) {
        words(
            renderer,
            if folded { "\u{203A}" } else { "\u{2304}" }.to_string(),
            Point::new(
                bounds.x + FOLD_LEFT + 4.0,
                row.y - if folded { 0.0 } else { 3.0 },
            ),
            (size, crate::ui::fonts::mono()),
            faded(rgb(colors.foreground), 0.6),
            text::Alignment::Left,
            bounds,
        );
    }
}
