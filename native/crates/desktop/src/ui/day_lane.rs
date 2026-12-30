//! The pieces of "The day in 30 seconds": the stretches of a session's lane and their colours.

use super::http_kit::fill;
use super::look::Look;
use super::tokens::R_PILL;
use crate::day_record::Stretch;
use iced::widget::{container, Space};
use iced::{Color, Element, Length, Padding};

/// How high a stretch is drawn.
pub const HEIGHT: f32 = 24.0;
const ROUND: f32 = 5.0;
const DOT: f32 = 10.0;

/// The colour of a stretch; without a state, of the time that is on record and holds nothing.
pub fn color(look: &Look, stretch: Option<Stretch>) -> Color {
    match stretch {
        Some(Stretch::Working) => look.work_beside_needs(),
        Some(Stretch::Needs) => look.p.needs,
        Some(Stretch::Finished) => look.p.done,
        Some(Stretch::Resting) => look.line_strong,
        None => look.fill_neutral,
    }
}

/// One stretch, as wide as its place, with a hair of room before the next.
pub fn stretch<'a, M: 'a>(look: &Look, state: Stretch) -> Element<'a, M> {
    let face = fill(color(look, Some(state)), ROUND, Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(HEIGHT));
    container(face)
        .padding(Padding {
            right: 1.0,
            ..Padding::ZERO
        })
        .into()
}

/// The ground of the time the record ran. Where it did not, nothing is drawn.
pub fn ground<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    fill(color(look, None), ROUND, Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(HEIGHT))
        .into()
}

/// The dot beside a word of the legend.
pub fn key<'a, M: 'a>(colour: Color) -> Element<'a, M> {
    fill(colour, R_PILL, Space::new())
        .width(Length::Fixed(DOT))
        .height(Length::Fixed(DOT))
        .into()
}
