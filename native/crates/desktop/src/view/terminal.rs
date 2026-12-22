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
    pane_index: usize,
    p: Palette,
) -> Element<'a, Msg> {
    let (_, cell_h) = app.cell();
    let size = app.settings.font_size;
    let dark = !app.settings.theme.is_light();
    let cursor = (focused && !pane.ended() && pane.offset == 0).then_some(pane.snapshot.cursor);
    let rows = pane.snapshot.lines.iter().enumerate().map(|(r, raw)| {
        let line = pane.display_line(raw);
        let file_segments = pane.launch.as_ref().and_then(|launch| {
            crate::file_links::cached_segments(&app.file_link_cache, &launch.cwd, &line)
                .map(<[_]>::to_vec)
        });
        let mut file_refs = Vec::new();
        let mut file_ranges = Vec::new();
        if let Some(segments) = &file_segments {
            let mut offset = 0usize;
            for segment in segments {
                let end = offset + segment.text.chars().count();
                if let Some(file) = &segment.link {
                    file_ranges.push((offset, end, file_refs.len()));
                    file_refs.push(file.clone());
                }
                offset = end;
            }
        }
        let runs = pane.snapshot.styles.get(r).map_or(&[][..], Vec::as_slice);
        let selected = pane.selection.filter(|s| {
            let (a, b) = s.ordered();
            !s.is_empty() && (a.row..=b.row).contains(&r)
        });
        let cursor_col = cursor
            .filter(|c| usize::from(c.row) == r && !dawsha_terminal::bidi::has_arabic(&line))
            .map(|c| usize::from(c.col));
        // Plain rows (most of them) skip the per-character work.
        // Rows with Arabic take the span path, so only the Arabic runs use the Arabic font.
        if cursor_col.is_none() && selected.is_none() && is_plain(runs) && file_ranges.is_empty() {
            return {
                text(line)
                    .font(crate::ui::fonts::terminal())
                    .size(size)
                    .line_height(iced::Pixels(cell_h))
                    .into()
            };
        }
        // Visual-order rows were turned back into reading order, so their runs no longer line up
        // character by character; they keep only the row's first look.
        let runs: Vec<Run> =
            if pane.kind.prints_visual_order() && dawsha_terminal::bidi::has_arabic(raw) {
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
        let hovered = app
            .hovered_cell()
            .filter(|(index, point)| *index == pane_index && point.row == r)
            .map(|(_, point)| point.col);
        let link_active = |start: usize, end: usize| {
            crate::file_links::link_should_underline(app.modifiers.control(), hovered, start..end)
        };
        let cell = |c: usize| Cell {
            look: look_at(&runs, c),
            selected: selected.is_some_and(|s| s.contains(Point { row: r, col: c })),
            cursor: Some(c) == cursor_col,
            link: file_ranges
                .iter()
                .find(|(start, end, _)| (*start..*end).contains(&c))
                .map(|(_, _, index)| *index),
            link_underlined: file_ranges
                .iter()
                .find(|(start, end, _)| (*start..*end).contains(&c))
                .is_some_and(|(start, end, _)| link_active(*start, *end)),
        };
        let spans = row_spans(
            &chars,
            &runs,
            cursor_col,
            &file_refs,
            cell,
            RowStyle {
                palette: &p,
                dark,
                font: crate::ui::fonts::terminal(),
            },
        );
        let folder = pane.launch.as_ref().map(|launch| launch.cwd.clone());
        rich_text(spans)
            .on_link_click(move |file| Msg::FileLinkClick(folder.clone().unwrap_or_default(), file))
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
    link: Option<usize>,
    link_underlined: bool,
}

struct RowStyle<'a> {
    palette: &'a Palette,
    dark: bool,
    font: iced::Font,
}

/// Splits a row into spans of characters that are drawn the same way. The row runs as far as its
/// text, its styled cells (a coloured background can reach past the last character) and the cursor.
fn row_spans<'a>(
    chars: &[char],
    runs: &[Run],
    cursor: Option<usize>,
    links: &[crate::file_links::FileRef],
    cell: impl Fn(usize) -> Cell,
    style: RowStyle<'_>,
) -> Vec<Span<'a, crate::file_links::FileRef, iced::Font>> {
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
        spans.push(cell_span(
            piece,
            kind,
            kind.link.and_then(|index| links.get(index)).cloned(),
            style.palette,
            style.dark,
            arabic,
            style.font,
        ));
        start = end;
    }
    spans
}

fn cell_span<'a>(
    piece: String,
    cell: Cell,
    link: Option<crate::file_links::FileRef>,
    p: &Palette,
    dark: bool,
    arabic: bool,
    terminal_font: iced::Font,
) -> Span<'a, crate::file_links::FileRef, iced::Font> {
    let look = paint(cell.look, p, dark);
    let family = if arabic {
        crate::ui::fonts::arabic()
    } else {
        terminal_font
    };
    let font = crate::ui::fonts::with_family(look.font, family);
    let mut s = span(piece)
        .font(font)
        .underline(look.underline)
        .strikethrough(look.strike);
    if let Some(link) = link {
        s = s.link(link).underline(cell.link_underlined);
    }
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
