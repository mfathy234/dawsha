//! Where the characters of one editor line are drawn, measured with the font and shaper that draw it,
//! so the caret, the selection and a click agree with the text in any script.

use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Renderer as TextRenderer};
use iced::advanced::text::{Shaping, Text, Wrapping};
use iced::{Pixels, Size};

/// A left-to-right mark before every line: the editor's lines read from the left, whatever they start with.
pub const BASE_MARK: char = '\u{200E}';

/// Where the text starts, from the editor's left edge.
pub const TEXT_LEFT: f32 = 85.0;

/// Where the line numbers end, from the editor's left edge.
pub const NUMBER_WIDTH: f32 = 58.0;

/// The space above the first line.
pub const PAD_TOP: f32 = 8.0;

/// The height of one line, the released editor's 1.7 times the text size.
pub fn line_height(font_size: f32) -> f32 {
    (font_size * 1.7).round().max(1.0)
}

/// The x of every caret boundary of a line: one per character and one after the last.
pub fn boundaries(line: &str, font_size: f32) -> Vec<f32> {
    let count = line.chars().count();
    if line.is_ascii() && !line.contains('\t') {
        let advance = measure("0000000000", font_size).1 / 10.0;
        let mut x = 0.0;
        return (0..=count)
            .map(|_| {
                let at = x;
                x += advance;
                at
            })
            .collect();
    }
    let (glyphs, _) = measure(line, font_size);
    let starts: Vec<usize> = line.char_indices().map(|(byte, _)| byte).collect();
    let mut left = vec![None; count];
    let mut right = vec![None; count];
    for glyph in &glyphs {
        let first = starts.partition_point(|byte| *byte < glyph.start);
        let last = starts.partition_point(|byte| *byte < glyph.end);
        let inside = last.saturating_sub(first).max(1);
        let part = glyph.w / inside as f32;
        for (step, index) in (first..last).enumerate() {
            let offset = part * step as f32;
            let (begin, end) = if glyph.rtl {
                (
                    glyph.x + glyph.w - offset,
                    glyph.x + glyph.w - offset - part,
                )
            } else {
                (glyph.x + offset, glyph.x + offset + part)
            };
            if let (Some(a), Some(b)) = (left.get_mut(index), right.get_mut(index)) {
                a.get_or_insert(begin);
                *b = Some(end);
            }
        }
    }
    let mut result: Vec<f32> = Vec::with_capacity(count + 1);
    for x in &left {
        let previous = result.last().copied().unwrap_or(0.0);
        result.push(x.unwrap_or(previous));
    }
    let end = right.last().copied().flatten().unwrap_or(0.0);
    result.push(end);
    result
}

/// The boundary nearest to `x` on a line, so a click lands where the caret is then drawn.
pub fn column_at_x(line: &str, x: f32, font_size: f32) -> usize {
    boundaries(line, font_size)
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        .map_or(0, |(column, _)| column)
}

/// The filled stretches `(x, width)` behind the characters `start..end` of a line.
pub fn selection_runs(line: &str, start: usize, end: usize, font_size: f32) -> Vec<(f32, f32)> {
    let edges = boundaries(line, font_size);
    let mut cells: Vec<(f32, f32)> = (start..end.min(edges.len().saturating_sub(1)))
        .filter_map(|index| Some((*edges.get(index)?, *edges.get(index + 1)?)))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    cells.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut runs: Vec<(f32, f32)> = Vec::new();
    for (from, to) in cells {
        match runs.last_mut() {
            Some(run) if from <= run.0 + run.1 + 0.5 => run.1 = run.1.max(to - run.0),
            _ => runs.push((from, to - from)),
        }
    }
    runs
}

struct Glyph {
    start: usize,
    end: usize,
    x: f32,
    w: f32,
    rtl: bool,
}

/// The glyphs of a line, with byte offsets into the line, and the line's width.
fn measure(line: &str, font_size: f32) -> (Vec<Glyph>, f32) {
    let content = format!("{BASE_MARK}{line}");
    let paragraph = <iced::Renderer as TextRenderer>::Paragraph::with_text(Text {
        content: content.as_str(),
        bounds: Size::INFINITE,
        size: Pixels(font_size),
        line_height: LineHeight::Absolute(Pixels(line_height(font_size))),
        font: super::fonts::mono(),
        align_x: Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    });
    let mark = BASE_MARK.len_utf8();
    let glyphs = paragraph
        .buffer()
        .layout_runs()
        .flat_map(|run| run.glyphs.iter())
        .filter(|glyph| glyph.start >= mark)
        .map(|glyph| Glyph {
            start: glyph.start - mark,
            end: glyph.end - mark,
            x: glyph.x,
            w: glyph.w,
            rtl: glyph.level.is_rtl(),
        })
        .collect();
    (glyphs, paragraph.min_width())
}
