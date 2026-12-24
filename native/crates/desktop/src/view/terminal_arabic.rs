//! A terminal row with Arabic in it.

use super::terminal::{cell_span, Cell, RowStyle};
use crate::app::Msg;
use crate::paint::paint;
use crate::ui::glyph_fonts::settled;
use dawsha_core::style::Run;
use iced::widget::rich_text;
use iced::widget::text::Span;
use iced::{Element, Length};

const LEFT_TO_RIGHT: char = '\u{200E}';
const ISOLATE_RTL: char = '\u{2067}';
const ISOLATE_END: char = '\u{2069}';
const WORD_BREAK: char = '\u{200B}';

struct Part {
    text: String,
    kind: Cell,
    arabic: bool,
}

pub(super) struct ArabicRow<'r> {
    pub(super) raw: &'r str,
    pub(super) runs: &'r [Run],
    pub(super) visual: bool,
    pub(super) height: f32,
    pub(super) size: f32,
}

impl ArabicRow<'_> {
    /// Either order is one flowing paragraph, so a word narrower than its cells leaves no hole and the direction
    /// of the whole row places its punctuation. A row in reading order starts from the right when Arabic does. A
    /// row already in visual order stays left to right, and each Arabic stretch of it is handed back in reading
    /// order as its own right-to-left isolate.
    pub(super) fn draw<'a>(
        self,
        cell: impl Fn(usize) -> Cell,
        cursor: Option<usize>,
        style: RowStyle<'_>,
    ) -> Element<'a, Msg> {
        let mut glyphs = crate::arabic_rows::glyphs(self.raw);
        let styled: usize = self.runs.iter().map(|r| usize::from(r.len)).sum();
        let after_cursor = cursor.map_or(0, |c| c + 1);
        glyphs.resize(
            glyphs.len().max(styled.min(4096)).max(after_cursor),
            " ".into(),
        );
        while glyphs.len() > after_cursor
            && glyphs.last().is_some_and(|g| g == " ")
            && cell(glyphs.len() - 1) == Cell::default()
        {
            glyphs.pop();
        }
        let rtl = !self.visual && crate::arabic_rows::is_rtl(self.raw);
        let pieces = if self.visual {
            crate::arabic_rows::visual_pieces(&glyphs)
        } else {
            vec![crate::arabic_rows::Piece {
                cells: 0..glyphs.len(),
                rtl: false,
            }]
        };
        let arabic = |glyph: &str| dawsha_terminal::bidi::has_arabic(glyph);
        let mut parts: Vec<Part> = Vec::new();
        for piece in pieces {
            let mut order: Vec<usize> = piece.cells.collect();
            if piece.rtl {
                order.reverse();
            }
            for (n, &i) in order.iter().enumerate() {
                let kind = cell(i);
                let is_arabic = arabic(&glyphs[i]);
                let open = piece.rtl && n == 0;
                match parts.last_mut() {
                    Some(last) if !open && last.kind == kind && last.arabic == is_arabic => {
                        last.text.push_str(&glyphs[i]);
                    }
                    _ => {
                        let mut text = String::new();
                        if open {
                            text.push(ISOLATE_RTL);
                        }
                        text.push_str(&glyphs[i]);
                        parts.push(Part {
                            text,
                            kind,
                            arabic: is_arabic,
                        });
                    }
                }
            }
            if piece.rtl {
                if let Some(last) = parts.last_mut() {
                    last.text.push(ISOLATE_END);
                }
            }
        }
        // The shaper orders the runs of one word wrongly in right-to-left text, so each change of typeface ends
        // the word. A change of colour alone does not, and its letters stay joined.
        for i in 1..parts.len() {
            let (before, after) = (&parts[i - 1], &parts[i]);
            let shape =
                |part: &Part| paint(part.kind.look, style.palette, style.dark, &part.text).font;
            // A space already ends the word.
            let spaced = before.text.ends_with(' ') || after.text.starts_with(' ');
            if !spaced && (before.arabic != after.arabic || shape(before) != shape(after)) {
                parts[i - 1].text.push(WORD_BREAK);
            }
        }
        // Lit cells are one span each: the widget places a lit right-to-left span of several letters wrongly.
        let parts = parts.into_iter().flat_map(|part| {
            let look = paint(part.kind.look, style.palette, style.dark, &part.text);
            let lit = part.kind.selected
                || part.kind.cursor
                || part.kind.web
                || part.kind.found.is_some()
                || look.bg.is_some()
                || look.underline
                || look.strike;
            let texts = if lit {
                crate::arabic_rows::glyphs(&part.text)
            } else {
                vec![part.text]
            };
            let (kind, arabic) = (part.kind, part.arabic);
            texts
                .into_iter()
                .map(move |text| Part { text, kind, arabic })
        });
        let mut parts: Vec<Part> = parts.collect();
        if self.visual {
            if let Some(first) = parts.first_mut() {
                first.text.insert(0, LEFT_TO_RIGHT);
            }
        }
        let mut previous = ' ';
        let spans: Vec<Span<'a, crate::file_links::FileRef, iced::Font>> = parts
            .into_iter()
            .map(|part| {
                let text = if style.ligatures || part.arabic {
                    part.text
                } else {
                    crate::arabic_rows::unjoined(previous, &part.text).into_owned()
                };
                previous = text.chars().last().unwrap_or(' ');
                let font = if part.arabic {
                    crate::ui::fonts::arabic()
                } else {
                    style.font
                };
                let look = paint(part.kind.look, style.palette, style.dark, &text);
                let font = settled(crate::ui::fonts::with_family(look.font, font));
                cell_span(text, part.kind, None, style.palette, style.dark, font)
            })
            .collect();
        let row = rich_text(spans)
            .size(self.size)
            .line_height(iced::Pixels(self.height))
            .wrapping(iced::widget::text::Wrapping::None);
        if rtl {
            return iced::widget::container(row)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .into();
        }
        row.into()
    }
}
