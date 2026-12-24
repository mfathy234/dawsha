//! A menu or hint placed at a point inside one region of a screen.

use iced::widget::{column, container, mouse_area, opaque, row, stack, Space};
use iced::{Element, Length};

/// Where the popup's top edge sits, and which side it hangs from.
#[derive(Debug, Clone, Copy)]
pub enum Place {
    /// `top` down and `left` in.
    Left { top: f32, left: f32 },
    /// `top` down and `right` in from the right edge.
    Right { top: f32, right: f32 },
}

/// `popup` over `base`; a press outside it sends `on_close`.
pub fn drop_down<'a, M: Clone + 'a>(
    base: impl Into<Element<'a, M>>,
    popup: impl Into<Element<'a, M>>,
    place: Place,
    on_close: M,
) -> Element<'a, M> {
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(on_close.clone());
    stack![
        base.into(),
        backdrop,
        placed(
            super::enter::enter(
                super::focus::layer_closing(opaque(popup), on_close),
                -super::motion::MENU_RISE,
                super::motion::MENU,
            ),
            place
        )
    ]
    .into()
}

/// `content` over `base` at a point, without catching presses elsewhere.
pub fn floating<'a, M: 'a>(
    base: impl Into<Element<'a, M>>,
    content: impl Into<Element<'a, M>>,
    place: Place,
) -> Element<'a, M> {
    stack![base.into(), placed(content, place)].into()
}

fn placed<'a, M: 'a>(content: impl Into<Element<'a, M>>, place: Place) -> Element<'a, M> {
    let (top, line) = match place {
        Place::Left { top, left } => (
            top,
            row![
                Space::new().width(Length::Fixed(left.max(0.0))),
                content.into()
            ],
        ),
        Place::Right { top, right } => (
            top,
            row![
                Space::new().width(Length::Fill),
                content.into(),
                Space::new().width(Length::Fixed(right.max(0.0)))
            ],
        ),
    };
    column![Space::new().height(Length::Fixed(top.max(0.0))), line]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
