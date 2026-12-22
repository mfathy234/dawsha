//! Shared hover regions for compact controls that appear on pointer entry.

use iced::widget::mouse_area;
use iced::Element;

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
