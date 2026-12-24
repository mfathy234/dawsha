//! Controls and actions that show while the pointer is on a block.

use iced::widget::{column, container, mouse_area, Space};
use iced::{Element, Length};

/// The room kept under the block: one line of quiet text actions.
const ROOM: f32 = super::tokens::SP4;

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

/// Wraps content with enter and exit messages while preserving its layout.
pub fn hover_area<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    on_enter: M,
    on_exit: M,
) -> Element<'a, M> {
    mouse_area(content.into())
        .on_enter(on_enter)
        .on_exit(on_exit)
        .into()
}
