//! A terminal row with Arabic in it.

use super::terminal::{cell_span, Cell, RowStyle};
use crate::app::Msg;
use dawsha_core::style::Run;
use iced::widget::rich_text;
use iced::widget::text::Span;
use iced::{Element, Length};

pub(super) struct ArabicRow<'r> {
    pub(super) raw: &'r str,
    pub(super) runs: &'r [Run],
    pub(super) visual: bool,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) size: f32,
}

impl ArabicRow<'_> {
    /// A program that wrote visual order keeps its columns, and each Arabic stretch is handed to the shaper in
    /// reading order. A row in reading order is one paragraph, which starts from the right when Arabic does.
    pub(super) fn draw<'a>(
        self,
        cell: impl Fn(usize) -> Cell,
        cursor: Option<usize>,
        style: RowStyle<'_>,
    ) -> Element<'a, Msg> {
        let mut glyphs = crate::arabic_rows::glyphs(self.raw);
        let styled: usize = self.runs.iter().map(|r| usize::from(r.len)).sum();
        let len = glyphs
            .len()
            .max(styled.min(4096))
            .max(cursor.map_or(0, |c| c + 1));
        glyphs.resize(len, " ".into());
        let arabic = |glyph: &str| dawsha_terminal::bidi::has_arabic(glyph);
        let spans = |order: Vec<usize>| {
            let mut spans: Vec<Span<'a, crate::file_links::FileRef, iced::Font>> = Vec::new();
            let mut at = 0;
            while at < order.len() {
                let kind = cell(order[at]);
                let is_arabic = arabic(&glyphs[order[at]]);
                let mut end = at + 1;
                while end < order.len()
                    && cell(order[end]) == kind
                    && arabic(&glyphs[order[end]]) == is_arabic
                {
                    end += 1;
                }
                let piece: String = order[at..end].iter().map(|&i| glyphs[i].as_str()).collect();
                let piece = if style.ligatures || is_arabic {
                    piece
                } else {
                    let before = at
                        .checked_sub(1)
                        .and_then(|i| glyphs[order[i]].chars().next());
                    crate::arabic_rows::unjoined(before.unwrap_or(' '), &piece).into_owned()
                };
                let font = if is_arabic {
                    crate::ui::fonts::arabic()
                } else {
                    style.font
                };
                spans.push(cell_span(
                    piece,
                    kind,
                    None,
                    style.palette,
                    style.dark,
                    font,
                ));
                at = end;
            }
            spans
        };
        let paragraph = |spans: Vec<Span<'a, crate::file_links::FileRef, iced::Font>>| {
            rich_text(spans)
                .size(self.size)
                .line_height(iced::Pixels(self.height))
                .wrapping(iced::widget::text::Wrapping::None)
        };
        if !self.visual {
            let row = paragraph(spans((0..len).collect()));
            // The shaper orders the paragraph; a right-to-left one ends at the row's right edge.
            if crate::arabic_rows::is_rtl(self.raw) {
                return iced::widget::container(row)
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .into();
            }
            return row.into();
        }
        let pieces = crate::arabic_rows::visual_pieces(&glyphs)
            .into_iter()
            .map(|piece| {
                let width = piece.cells.len() as f32 * self.width;
                let order: Vec<usize> = if piece.rtl {
                    piece.cells.rev().collect()
                } else {
                    piece.cells.collect()
                };
                iced::widget::container(paragraph(spans(order)))
                    .width(Length::Fixed(width))
                    .into()
            });
        iced::widget::Row::with_children(pieces)
            .height(Length::Fixed(self.height))
            .into()
    }
}
