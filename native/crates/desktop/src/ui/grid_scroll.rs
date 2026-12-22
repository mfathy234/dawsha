//! The data grid's scrollables: the cells with their bars, the parts that follow them and the
//! vertical bar at the grid's right edge.

use super::look::Look;
use iced::widget::{scrollable, Space};
use iced::{Element, Length};

/// A scrollable that follows another one, with no bar of its own.
pub fn follower<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    id: iced::widget::Id,
    horizontal: bool,
) -> scrollable::Scrollable<'a, M> {
    let bar = scrollable::Scrollbar::hidden();
    let direction = if horizontal {
        scrollable::Direction::Horizontal(bar)
    } else {
        scrollable::Direction::Vertical(bar)
    };
    scrollable(content).id(id).direction(direction)
}

/// The scrollable holding the cells, with both bars.
pub fn body_scroll<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    id: iced::widget::Id,
    on_scroll: impl Fn(f32, f32) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let bar = |size: u32| {
        scrollable::Scrollbar::new()
            .width(size)
            .scroller_width(size)
    };
    scrollable(content)
        .id(id)
        .direction(scrollable::Direction::Both {
            vertical: bar(0),
            horizontal: bar(8),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .on_scroll(move |viewport| {
            let at = viewport.absolute_offset();
            on_scroll(at.x, at.y)
        })
        .style(move |theme, status| super::layout::scroll_style(&look, theme, status))
        .into()
}

/// The grid's vertical scrollbar on its own, over rows `rows` pixels tall in all.
pub fn edge_scroll<'a, M: 'a>(
    look: &Look,
    rows: f32,
    id: iced::widget::Id,
    on_scroll: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let bar = scrollable::Scrollbar::new().width(8).scroller_width(8);
    scrollable(Space::new().height(Length::Fixed(rows)))
        .id(id)
        .direction(scrollable::Direction::Vertical(bar))
        .width(Length::Fill)
        .height(Length::Fill)
        .on_scroll(move |viewport| on_scroll(viewport.absolute_offset().y))
        .style(move |theme, status| super::layout::scroll_style(&look, theme, status))
        .into()
}
