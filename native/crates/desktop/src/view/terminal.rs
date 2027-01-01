//! The terminal text of a pane: rows split into styled spans, with the selection and the cursor.

use super::terminal_arabic::ArabicRow;
use crate::app::{App, Msg};
use crate::highlights::first_match;
use crate::paint::paint;
use crate::pane::Pane;
use crate::selection::Point;
use crate::theme::Palette;
use crate::ui::glyph_fonts;
use crate::ui::keyed_rows::{key, keyed_rows};
use dawsha_core::style::{is_plain, look_at, Look, Run};
use iced::widget::text::Shaping;
use iced::widget::text::{Span, Wrapping};
use iced::widget::{rich_text, span, text, Column};
use iced::{Element, Length};

pub(super) fn terminal_text<'a>(
    app: &'a App,
    pane: &'a Pane,
    focused: bool,
    pane_index: usize,
    p: Palette,
) -> Element<'a, Msg> {
    let (skip, fit) = crate::app::rows_window(app, pane_index);
    terminal_snapshot(
        app,
        &pane.snapshot,
        pane.kind,
        pane.selection,
        focused && !pane.ended() && pane.offset == 0,
        Links {
            zoom: pane.mine.zoom.map(f32::from),
            window: Some((skip, fit)),
            found: super::term_find_bar::marks(app, pane),
            web: hovered_web(app, pane, pane_index),
            files: pane
                .launch
                .as_ref()
                .map(|launch| (pane_index, launch.cwd.as_str())),
            pane: Some(pane),
        },
        p,
    )
}

/// The web address under the pointer in this pane: its row and characters.
pub(super) fn hovered_web(
    app: &App,
    pane: &Pane,
    pane_index: usize,
) -> Option<(usize, crate::web_links::Found)> {
    let (_, point) = app.hovered_cell().filter(|(i, _)| *i == pane_index)?;
    crate::web_links::at(pane, point.row, point.col).map(|found| (point.row, found))
}

/// What a terminal's rows lead to; a replay has neither.
#[derive(Default)]
pub(super) struct Links<'a> {
    /// The pane's own text size.
    zoom: Option<f32>,
    /// The rows left out above and the rows that fit; a replay draws them all.
    window: Option<(usize, usize)>,
    /// Find's matches on screen: row, characters and whether it is the current one.
    found: Vec<(usize, usize, usize, bool)>,
    /// The web address under the pointer: its row and characters.
    web: Option<(usize, crate::web_links::Found)>,
    /// The pane's place and folder, for the files its rows name.
    files: Option<(usize, &'a str)>,
    /// The pane itself, for the hyperlinks its program printed.
    pane: Option<&'a Pane>,
}

/// Draws a terminal snapshot, with its cursor or without.
pub(super) fn terminal_snapshot<'a>(
    app: &'a App,
    snapshot: &dawsha_core::snapshot::Snapshot,
    kind: crate::pane::Kind,
    selection: Option<crate::selection::Selection>,
    with_cursor: bool,
    links: Links<'a>,
    p: Palette,
) -> Element<'a, Msg> {
    let Links {
        zoom,
        window,
        found,
        web,
        files: links,
        pane,
    } = links;
    let size = zoom.unwrap_or(app.settings.font_size);
    let cell_h = crate::ui::paper::terminal_row(size);
    let rule = crate::ui::paper::terminal_rule(&crate::ui::Look::new(p));
    let dark = !app.settings.theme.is_light();
    let cursor = with_cursor.then_some(snapshot.cursor);
    let ligatures = app.settings.terminal_text.ligatures;
    let shaping = if ligatures {
        Shaping::Advanced
    } else {
        Shaping::Auto
    };
    let (skip, fit) = window.unwrap_or((0, snapshot.lines.len()));
    let shown = snapshot.lines.iter().enumerate().skip(skip).take(fit);
    let row = |r: usize, raw: &String| -> Element<'a, Msg> {
        let line = crate::pane::display_line(raw, kind.prints_visual_order());
        let file_segments = links.and_then(|(_, folder)| {
            crate::file_links::cached_segments(&app.file_link_cache, folder, &line)
                .map(<[_]>::to_vec)
        });
        let mut file_refs = Vec::new();
        let mut file_ranges = Vec::new();
        // The program's own links go first: where a path in the words overlaps one, the link counts.
        if let (Some((_, folder)), Some(pane)) = (links, pane) {
            for (start, end, file) in
                crate::file_links::hyperlinked(&app.file_link_cache, folder, pane, r)
            {
                file_ranges.push((start, end, file_refs.len()));
                file_refs.push(file);
            }
        }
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
        let runs = snapshot.styles.get(r).map_or(&[][..], Vec::as_slice);
        let selected = selection.filter(|s| {
            let (a, b) = s.ordered();
            !s.is_empty() && (a.row..=b.row).contains(&r)
        });
        let found_here: Vec<(usize, usize, bool)> = found
            .iter()
            .filter(|(row, ..)| *row == r)
            .map(|&(_, start, end, current)| (start, end, current))
            .collect();
        let find_mark = |c: usize| {
            found_here
                .iter()
                .find(|(start, end, _)| (*start..*end).contains(&c))
                .map(|&(_, _, current)| current)
        };
        let cursor_col = cursor
            .filter(|c| usize::from(c.row) == r)
            .map(|c| usize::from(c.col));
        let web_range = web
            .as_ref()
            .filter(|(row, _)| *row == r)
            .map(|(_, found)| found.start..found.end);
        let matched = (cursor.is_some_and(|c| r < usize::from(c.row))
            && app.settings.highlights.enabled)
            .then(|| first_match(&app.settings.highlights.rules, &line).map(|rule| rule.color))
            .flatten();
        let mark = |row, color: Option<crate::highlights::Color>| {
            let tint = color.map(|color| color.tint());
            crate::ui::highlighted(
                row,
                tint,
                !dark,
                Length::Fixed(cell_h),
                crate::theme::PANE_PAD,
            )
        };
        if dawsha_terminal::bidi::has_arabic(raw) {
            let row = ArabicRow {
                raw,
                runs,
                visual: kind.prints_visual_order(),
                height: cell_h,
                size,
            };
            let style = RowStyle {
                palette: &p,
                dark,
                font: crate::ui::fonts::terminal(),
                size,
                ligatures,
            };
            let drawn = row.draw(
                |c| Cell {
                    look: look_at(runs, c),
                    selected: selected.is_some_and(|s| s.contains(Point { row: r, col: c })),
                    cursor: Some(c) == cursor_col,
                    web: web_range.as_ref().is_some_and(|range| range.contains(&c)),
                    link: None,
                    link_underlined: false,
                    found: find_mark(c),
                },
                cursor_col,
                style,
            );
            return mark(drawn, matched);
        }
        // Plain rows (most of them) skip the per-character work.
        // Rows with Arabic take the span path, so only the Arabic runs use the Arabic font.
        if cursor_col.is_none()
            && selected.is_none()
            && is_plain(runs)
            && file_ranges.is_empty()
            && web_range.is_none()
            && found_here.is_empty()
        {
            // Basic shaping joins nothing; a row that needs the full shaper is kept apart symbol by symbol.
            let line = if ligatures || line.is_ascii() {
                line
            } else {
                crate::arabic_rows::unjoined(' ', &line).into_owned()
            };
            let mut parts = glyph_fonts::parts(&line, crate::ui::fonts::terminal());
            if let [(line, font, share)] = parts.as_mut_slice() {
                let plain = text(std::mem::take(line))
                    .shaping(shaping)
                    .font(*font)
                    .size(size * *share)
                    .line_height(iced::Pixels(cell_h));
                return mark(plain.into(), matched);
            }
            let spans: Vec<Span<'_, (), iced::Font>> = parts
                .into_iter()
                .map(|(part, font, share)| span(part).font(font).size(size * share))
                .collect();
            let mixed = rich_text(spans)
                .size(size)
                .line_height(iced::Pixels(cell_h));
            return mark(mixed.into(), matched);
        }
        let chars: Vec<char> = line.chars().collect();
        let hovered = app
            .hovered_cell()
            .filter(|(index, point)| {
                links.is_some_and(|(pane, _)| *index == pane) && point.row == r
            })
            .map(|(_, point)| point.col);
        let link_active = |start: usize, end: usize| {
            crate::file_links::link_should_underline(app.modifiers.command(), hovered, start..end)
        };
        let cell = |c: usize| Cell {
            look: look_at(runs, c),
            selected: selected.is_some_and(|s| s.contains(Point { row: r, col: c })),
            cursor: Some(c) == cursor_col,
            web: web_range.as_ref().is_some_and(|range| range.contains(&c)),
            found: find_mark(c),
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
            runs,
            cursor_col,
            &file_refs,
            cell,
            RowStyle {
                palette: &p,
                dark,
                font: crate::ui::fonts::terminal(),
                size,
                ligatures,
            },
        );
        let folder = links.map(|(_, folder)| folder.to_string());
        let rich = rich_text(spans)
            .on_link_click(move |file| {
                let folder = folder.clone().unwrap_or_default();
                Msg::Term(crate::app::term_tools::TermMsg::LinkClick(folder, file))
            })
            .size(size)
            .line_height(iced::Pixels(cell_h));
        mark(rich.into(), matched)
    };
    keyed_rows(cell_h, rule, shown.map(|(r, raw)| (key(raw), row(r, raw))))
}

/// One logical line of the history, made of the screen rows it wrapped over.
pub(super) fn history_line<'a>(
    app: &App,
    rows: &[dawsha_core::message::HistoryRow],
    kind: crate::pane::Kind,
    p: Palette,
) -> Element<'a, Msg> {
    let wraps = Wrapping::default();
    sized_line(app, rows, kind, p, (app.settings.font_size, wraps))
}

/// [`history_line`] at a size of its own.
pub(super) fn sized_line<'a>(
    app: &App,
    rows: &[dawsha_core::message::HistoryRow],
    kind: crate::pane::Kind,
    p: Palette,
    (size, wraps): (f32, Wrapping),
) -> Element<'a, Msg> {
    let dark = !app.settings.theme.is_light();
    let font = crate::ui::fonts::terminal();
    let mut chars = Vec::new();
    let mut looks = Vec::new();
    for row in rows {
        for (at, c) in row.text.chars().enumerate() {
            chars.push(c);
            looks.push(look_at(&row.runs, at));
        }
    }
    let printed: String = chars.iter().collect();
    if dawsha_terminal::bidi::has_arabic(&printed) {
        let drawn = rows.iter().map(|row| {
            let line = ArabicRow {
                raw: &row.text,
                runs: &row.runs,
                visual: kind.prints_visual_order(),
                height: app.cell().1 * size / app.settings.font_size.max(1.0),
                size,
            };
            let style = RowStyle {
                palette: &p,
                dark,
                font,
                size,
                ligatures: app.settings.terminal_text.ligatures,
            };
            let cell = |c| Cell {
                look: look_at(&row.runs, c),
                ..Cell::default()
            };
            line.draw(cell, None, style)
        });
        return Column::with_children(drawn).width(Length::Fill).into();
    }
    if chars.is_empty() {
        chars.push(' ');
        looks.push(Look::default());
    }
    let mut spans: Vec<Span<'a, (), iced::Font>> = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = start + 1;
        while end < chars.len() && looks[end] == looks[start] {
            end += 1;
        }
        let piece: String = chars[start..end].iter().collect();
        let look = paint(looks[start], &p, dark, &piece);
        let face = crate::ui::fonts::with_family(look.font, font);
        for (part, font, share) in glyph_fonts::parts(&piece, face) {
            let mut s = span(part)
                .font(font)
                .size(size * share)
                .color(look.fg)
                .underline(look.underline)
                .strikethrough(look.strike);
            if let Some(bg) = look.bg {
                s = s.background(bg);
            }
            spans.push(s);
        }
        start = end;
    }
    rich_text(spans).size(size).wrapping(wraps).into()
}

/// What decides how one character is drawn.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) struct Cell {
    pub(super) look: Look,
    pub(super) selected: bool,
    pub(super) cursor: bool,
    pub(super) link: Option<usize>,
    pub(super) link_underlined: bool,
    /// Part of the web address under the pointer.
    pub(super) web: bool,
    /// Part of one of find's matches; true for the current one.
    pub(super) found: Option<bool>,
}

pub(super) struct RowStyle<'a> {
    pub(super) palette: &'a Palette,
    pub(super) dark: bool,
    pub(super) font: iced::Font,
    pub(super) size: f32,
    pub(super) ligatures: bool,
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
        let mut end = start + 1;
        while end < len && cell(end) == kind {
            end += 1;
        }
        let piece: String = (start..end)
            .map(|i| chars.get(i).copied().unwrap_or(' '))
            .collect();
        let piece = if style.ligatures {
            piece
        } else {
            let before = start.checked_sub(1).and_then(|i| chars.get(i)).copied();
            crate::arabic_rows::unjoined(before.unwrap_or(' '), &piece).into_owned()
        };
        let look = paint(kind.look, style.palette, style.dark, &piece);
        let font = crate::ui::fonts::with_family(look.font, style.font);
        for (part, font, share) in glyph_fonts::parts(&piece, font) {
            let link = kind.link.and_then(|index| links.get(index)).cloned();
            let drawn = cell_span(part, kind, link, style.palette, style.dark, font);
            spans.push(drawn.size(style.size * share));
        }
        start = end;
    }
    spans
}

pub(super) fn cell_span<'a>(
    piece: String,
    cell: Cell,
    link: Option<crate::file_links::FileRef>,
    p: &Palette,
    dark: bool,
    font: iced::Font,
) -> Span<'a, crate::file_links::FileRef, iced::Font> {
    let look = paint(cell.look, p, dark, &piece);
    let mut s = span(piece)
        .font(font)
        .underline(look.underline || cell.web)
        .strikethrough(look.strike);
    if let Some(link) = link {
        s = s.link(link).underline(cell.link_underlined);
    }
    if cell.cursor {
        // Notebook's pen is lighter than its fill, and the cursor is the pen.
        let (fill, ink) = if p.lantern.is_some_and(|l| l.outline.is_some()) {
            (p.terminal.cursor, p.terminal.cursor_accent)
        } else {
            (p.accent, p.on_accent)
        };
        return s.background(fill).color(ink);
    }
    if let Some(current) = cell.found {
        return s
            .background(crate::paint::found(dark, current))
            .color(look.fg);
    }
    let s = s.color(look.fg);
    match (cell.selected, look.bg) {
        (true, _) => s.background(p.selection),
        (false, Some(bg)) => s.background(bg),
        (false, None) => s,
    }
}
