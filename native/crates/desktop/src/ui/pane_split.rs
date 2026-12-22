//! Resizable request and response pane layout.

use super::Look;
use iced::widget::pane_grid::{self, Content, State};
use iced::{Element, Length};

/// Draws a resizable pane grid using the shared quiet split appearance.
pub fn split_grid<'a, T: 'a, M: 'a>(
    look: &Look,
    state: &'a State<T>,
    pane: impl Fn(pane_grid::Pane, &'a T, bool) -> Element<'a, M> + 'a,
    on_resize: impl Fn(pane_grid::ResizeEvent) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    pane_grid::PaneGrid::new(state, move |id, value, maximized| {
        Content::new(pane(id, value, maximized))
    })
    .on_resize(6, on_resize)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| pane_grid::Style {
        hovered_region: pane_grid::Highlight {
            background: iced::Background::Color(super::look::alpha(look.p.well, 0.0)),
            border: iced::Border::default(),
        },
        picked_split: pane_grid::Line {
            color: look.line_strong,
            width: 2.0,
        },
        hovered_split: pane_grid::Line {
            color: look.focus,
            width: 2.0,
        },
    })
    .into()
}
