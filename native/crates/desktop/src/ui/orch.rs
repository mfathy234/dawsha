//! The surfaces only the Orchestrator's screens use: a filled block, the person's words, the message card and one
//! agent's share of an hour.

use super::{tokens, Look};
use dawsha_usage::agent::Agent;
use iced::widget::{container, Space};
use iced::{Color, Element, Length};

/// The corner of the person's words and of the message card.
const R_BUBBLE: f32 = 14.0;
const R_COMPOSER: f32 = 16.0;
const R_SHARE: f32 = 3.0;

/// The question, the result and the failure: a filled card the width of its place.
pub fn block<'a, M: 'a>(
    look: &Look,
    fill: Color,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let ink = look.p.text;
    container(content)
        .width(Length::Fill)
        .padding(tokens::SP4)
        .style(move |_| container::Style {
            text_color: Some(ink),
            background: Some(fill.into()),
            border: iced::border::rounded(tokens::R_CARD),
            ..container::Style::default()
        })
        .into()
}

/// What the person said, at most `max` wide.
pub fn bubble<'a, M: 'a>(
    look: &Look,
    max: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = look.fill_neutral;
    let ink = look.p.text;
    container(content)
        .padding([10.0, R_BUBBLE])
        .max_width(max)
        .style(move |_| container::Style {
            text_color: Some(ink),
            background: Some(fill.into()),
            border: iced::border::rounded(R_BUBBLE),
            ..container::Style::default()
        })
        .into()
}

/// A worker's question on one line: who asked, quiet, then the words.
pub fn question<'a, M: 'a>(look: &Look, who: String, words: String) -> Element<'a, M> {
    let (size, line, font) = super::Role::Secondary.metrics();
    let quiet = iced::widget::span(who).color(look.p.text2);
    let said = iced::widget::span(words.clone())
        .color(look.p.text)
        .font(super::typo::font_for(&words, font));
    iced::widget::rich_text::<(), M, _, _>([quiet, said])
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(line.into()))
        .font(font)
        .width(Length::Fill)
        .into()
}

/// The card the message box and its Send button sit in.
pub fn composer<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let ring = look.field_ring;
    let fill = look.p.surface;
    container(content)
        .padding(tokens::SP3)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(R_COMPOSER).color(ring).width(1.0),
            ..container::Style::default()
        })
        .into()
}

/// One agent's colour in the night's bars.
pub fn worker_colour(look: &Look, theme: crate::settings::Theme, kind: &str) -> Color {
    let charted = match kind {
        "codex" => Agent::Codex,
        "agy" => Agent::Agy,
        "local" => return crate::theme::maker_mark(dawsha_models::Maker::Local, theme).1,
        _ => Agent::Claude,
    };
    super::agent_color(look, theme, charted)
}

/// The small square a colour has in the legend under the bars.
pub fn swatch<'a, M: 'a>(colour: Color) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fixed(10.0))
        .height(Length::Fixed(10.0))
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: iced::border::rounded(R_SHARE),
            ..container::Style::default()
        })
        .into()
}

/// A part of an hour's bar, `weight` of a hundred wide.
pub fn share<'a, M: 'a>(colour: Color, weight: u16) -> Element<'a, M> {
    container(Space::new())
        .width(Length::FillPortion(weight))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: iced::border::rounded(R_SHARE),
            ..container::Style::default()
        })
        .into()
}
