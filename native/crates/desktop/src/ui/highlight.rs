//! Text with the matches of a search marked.

use super::look::{alpha, Ink, Look};
use super::typo::Role;
use dawsha_timeline::timeline::highlight_parts;
use iced::widget::{rich_text, span};
use iced::{Element, Length};

/// `content` filling its width, every match of `query` on the warning tint.
pub fn found_text<'a, M: 'a>(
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

const HIT_HEIGHT: f32 = 28.0;
const HIT_NUMBER: f32 = 30.0;

/// The part of a line to show in `columns` so its first match is in sight, with the matches moved to suit.
fn around(text: &str, ranges: &[(usize, usize)], columns: usize) -> (String, Vec<(usize, usize)>) {
    let Some(&(first, last)) = ranges.first() else {
        return (text.to_string(), Vec::new());
    };
    if text[..last].chars().count() < columns {
        return (text.to_string(), ranges.to_vec());
    }
    // A third of the room before the match, more when the line ends before the room does.
    let tail = text[first..].chars().count();
    let lead = (columns / 3).max(columns.saturating_sub(tail + 1));
    let cut = text[..first]
        .char_indices()
        .rev()
        .nth(lead.saturating_sub(1))
        .map_or(0, |(at, _)| at);
    if cut == 0 {
        return (text.to_string(), ranges.to_vec());
    }
    let mark = "\u{2026}";
    let moved = ranges
        .iter()
        .filter(|range| range.0 >= cut)
        .map(|range| (range.0 - cut + mark.len(), range.1 - cut + mark.len()))
        .collect();
    (format!("{mark}{}", &text[cut..]), moved)
}

/// One line a search found: its number, then the text around the match, the match tinted and underlined.
pub fn hit_row<'a, M: Clone + 'a>(
    look: &Look,
    number: usize,
    text: String,
    ranges: Vec<(usize, usize)>,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, _) = Role::MonoSm.metrics();
    let found = iced::widget::responsive(move |space| {
        let advance = super::text_width("0", Role::MonoSm, None).max(1.0);
        let (shown, marks) = around(&text, &ranges, (space.width / advance) as usize);
        let tint = alpha(look.p.accent, 28.0);
        let mut spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> = Vec::new();
        let mut at = 0;
        for (from, to) in marks {
            spans.push(span(shown[at..from].to_string()));
            spans.push(
                span(shown[from..to].to_string())
                    .background(tint)
                    .underline(true),
            );
            at = to;
        }
        spans.push(span(shown[at..].to_string()));
        iced::widget::container(
            rich_text(spans)
                .size(size)
                .font(super::fonts::mono())
                .color(look.p.text)
                .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .center_y(Length::Fill)
        .clip(true)
        .into()
    });
    let number = iced::widget::container(super::tc(
        &look,
        Role::MonoSm,
        Ink::Text3,
        number.to_string(),
    ))
    .align_right(Length::Fixed(HIT_NUMBER));
    let face = iced::widget::row![number, found]
        .spacing(super::tokens::SP2)
        .align_y(iced::Alignment::Center)
        .height(Length::Fill);
    super::press::press(face)
        .width(Length::Fill)
        .height(Length::Fixed(HIT_HEIGHT))
        .padding([0.0, super::tokens::SP2])
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: match status {
                iced::widget::button::Status::Hovered => Some(look.hover.into()),
                iced::widget::button::Status::Pressed => Some(look.press.into()),
                _ => None,
            },
            border: iced::border::rounded(super::tokens::R_CONTROL),
            text_color: look.p.text,
            ..iced::widget::button::Style::default()
        })
        .into()
}
