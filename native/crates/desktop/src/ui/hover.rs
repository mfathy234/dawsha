//! Quiet actions that show under a block while the pointer is on it.

use iced::widget::{column, container, Space};
use iced::{Element, Length};

/// The room kept under the block for its actions.
const ROOM: f32 = 24.0;

pub fn hover_actions<'a, M: 'a>(
    base: impl Into<Element<'a, M>>,
    actions: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    iced::widget::hover(
        column![base.into(), Space::new().height(Length::Fixed(ROOM))],
        container(actions)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_right(Length::Fill)
            .align_bottom(Length::Fill),
    )
}
