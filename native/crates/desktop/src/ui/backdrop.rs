//! The background picture: the layer that fills the session grid behind the panes, and the framed
//! preview Settings shows of the same picture.

use super::look::Look;
use super::tokens::R_CARD;
use iced::widget::{container, image};
use iced::{Border, ContentFit, Element, Length};

/// The picture filling its whole area, cropped so that its shape is kept.
pub fn backdrop<'a, M: 'a>(handle: &image::Handle) -> Element<'a, M> {
    image(handle.clone())
        .content_fit(ContentFit::Cover)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The picture in a box of the given size with a hairline border, as Settings shows it.
pub fn preview<'a, M: 'a>(
    look: &Look,
    handle: &image::Handle,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    container(backdrop(handle))
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                color: look.line,
                width: 1.0,
                radius: R_CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
}
