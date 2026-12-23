//! Text with the matches of a search marked.

use super::look::{alpha, Ink, Look};
use super::typo::Role;
use dawsha_timeline::timeline::highlight_parts;
use iced::widget::{rich_text, span};
use iced::{Element, Length};

/// `content` filling its width, every match of `query` on the warning tint.
pub fn highlighted<'a, M: 'a>(
    look: &Look,
    role: Role,
    ink: Ink,
    content: &str,
    query: &str,
) -> Element<'a, M> {
    let (size, line_px, font) = role.metrics();
    let mark = alpha(look.p.needs, 35.0);
    let spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> = highlight_parts(content, query)
        .into_iter()
        .map(|part| {
            let piece = span(part.text);
            if part.matched {
                piece.background(mark)
            } else {
                piece
            }
        })
        .collect();
    let color = look.ink(ink);
    rich_text(spans)
        .size(size)
        .font(font)
        .color(color)
        .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}
