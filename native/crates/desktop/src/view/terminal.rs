//! The terminal text of a pane: rows split into styled spans, with the selection and the cursor.

use crate::app::{App, Msg};
use crate::paint::paint;
use crate::pane::Pane;
use crate::selection::Point;
use crate::theme::Palette;
use dawsha_core::style::{is_plain, look_at, Look, Run};
use iced::widget::text::Span;
use iced::widget::{rich_text, span, text, Column};
use iced::{Element, Length};

pub(super) fn terminal_text<'a>(
    app: &'a App,
    pane: &'a Pane,
    focused: bool,
    p: Palette,
) -> Element<'a, Msg> {
    terminal_snapshot(
        app,
        &pane.snapshot,
        pane.kind,
        pane.offset,
        pane.selection,
        focused,
        p,
    )
}

/// Draws a detached terminal snapshot with the same styled cell renderer as a live pane.
pub(super) fn terminal_snapshot<'a>(
    app: &'a App,
    snapshot: &dawsha_core::snapshot::Snapshot,
    kind: crate::pane::Kind,
    offset: u32,
    selection: Option<crate::selection::Selection>,
    focused: bool,
    p: Palette,
) -> Element<'a, Msg> {
    let (_, cell_h) = app.cell();
    let size = app.settings.font_size;
    let dark = !app.settings.theme.is_light();
    let cursor = (focused && offset == 0).then_some(snapshot.cursor);
    let rows = snapshot.lines.iter().enumerate().map(|(r, raw)| {
        let line = crate::pane::display_line(raw, kind.prints_visual_order());
        let runs = snapshot.styles.get(r).map_or(&[][..], Vec::as_slice);
        let selected = selection.filter(|s| {
            let (a, b) = s.ordered();
            !s.is_empty() && (a.row..=b.row).contains(&r)
        });
        let cursor_col = cursor
            .filter(|c| usize::from(c.row) == r && !dawsha_terminal::bidi::has_arabic(&line))
            .map(|c| usize::from(c.col));
        // Plain rows (most of them) skip the per-character work.
        // Rows with Arabic take the span path, so only the Arabic runs use the Arabic font.
        if cursor_col.is_none()
            && selected.is_none()
            && is_plain(runs)
            && !line.chars().any(is_arabic)
        {
            return text(line)
                .font(crate::ui::fonts::terminal())
                .size(size)
                .line_height(iced::Pixels(cell_h))
                .into();
        }
        // Visual-order rows were turned back into reading order, so their runs no longer line up
        // character by character; they keep only the row's first look.
        let runs: Vec<Run> = if kind.prints_visual_order() && dawsha_terminal::bidi::has_arabic(raw)
        {
            runs.first()
                .map(|r| {
                    vec![Run {
                        len: u16::MAX,
                        look: r.look,
                    }]
                })
                .unwrap_or_default()
        } else {
            runs.to_vec()
        };
        let chars: Vec<char> = line.chars().collect();
        let cell = |c: usize| Cell {
            look: look_at(&runs, c),
            selected: selected.is_some_and(|s| s.contains(Point { row: r, col: c })),
            cursor: Some(c) == cursor_col,
        };
        let spans = row_spans(&chars, &runs, cursor_col, cell, &p, dark);
        rich_text(spans)
            .size(size)
            .line_height(iced::Pixels(cell_h))
            .into()
    });
    Column::with_children(rows).width(Length::Fill).into()
}

/// What decides how one character is drawn.
#[derive(Clone, Copy, PartialEq)]
struct Cell {
    look: Look,
    selected: bool,
    cursor: bool,
}

/// Splits a row into spans of characters that are drawn the same way. The row runs as far as its
/// text, its styled cells (a coloured background can reach past the last character) and the cursor.
fn row_spans<'a>(
    chars: &[char],
    runs: &[Run],
    cursor: Option<usize>,
    cell: impl Fn(usize) -> Cell,
    p: &Palette,
    dark: bool,
) -> Vec<Span<'a, (), iced::Font>> {
    let styled: usize = runs.iter().map(|r| usize::from(r.len)).sum();
    let len = chars
        .len()
        .max(styled.min(4096))
        .max(cursor.map_or(0, |c| c + 1));
    let mut spans = Vec::new();
    let mut start = 0;
    while start < len {
        let kind = cell(start);
        let arabic = chars.get(start).copied().is_some_and(is_arabic);
        let mut end = start + 1;
        while end < len
            && cell(end) == kind
            && chars.get(end).copied().is_some_and(is_arabic) == arabic
        {
            end += 1;
        }
        let piece: String = (start..end)
            .map(|i| chars.get(i).copied().unwrap_or(' '))
            .collect();
        spans.push(cell_span(piece, kind, p, dark, arabic));
        start = end;
    }
    spans
}

fn cell_span<'a>(
    piece: String,
    cell: Cell,
    p: &Palette,
    dark: bool,
    arabic: bool,
) -> Span<'a, (), iced::Font> {
    let look = paint(cell.look, p, dark);
    let font = if arabic {
        crate::ui::fonts::with_family(look.font, crate::ui::fonts::arabic())
    } else {
        look.font
    };
    let s = span(piece)
        .font(font)
        .underline(look.underline)
        .strikethrough(look.strike);
    if cell.cursor {
        return s.background(p.accent).color(p.on_accent);
    }
    let s = s.color(look.fg);
    match (cell.selected, look.bg) {
        (true, _) => s.background(p.selection),
        (false, Some(bg)) => s.background(bg),
        (false, None) => s,
    }
}

fn is_arabic(character: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&character)
        || ('\u{0750}'..='\u{077f}').contains(&character)
        || ('\u{08a0}'..='\u{08ff}').contains(&character)
}
