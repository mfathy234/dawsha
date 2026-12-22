//! Accessible drag strips used to resize the Files columns and bottom panel.

use super::look::Look;
use super::tokens::*;
use iced::widget::{column, mouse_area, row, Space};
use iced::{Element, Length};

/// Direction in which a splitter separates its panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Separates left and right panes.
    Vertical,
    /// Separates top and bottom panes.
    Horizontal,
}

/// Which edge of the drag strip carries the seam: the one that touches the neighbour in another colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeamEdge {
    /// The left or top edge.
    Start,
    /// The right or bottom edge.
    End,
}

/// A five pixel drag strip with a one pixel seam and the matching resize cursor. The other four
/// pixels stay clear, so they show the colour of the panel being resized.
pub fn splitter<'a, M: Clone + 'a>(
    look: &Look,
    axis: SplitAxis,
    edge: SeamEdge,
    label: &'static str,
    on_start: M,
    on_end: M,
) -> Element<'a, M> {
    let strip: Element<'a, M> = match axis {
        SplitAxis::Vertical => {
            let clear = Space::new().width(Length::Fixed(SP1));
            match edge {
                SeamEdge::Start => row![super::card::seam_v(look), clear],
                SeamEdge::End => row![clear, super::card::seam_v(look)],
            }
        }
        .width(Length::Fixed(5.0))
        .height(Length::Fill)
        .into(),
        SplitAxis::Horizontal => {
            let clear = Space::new().height(Length::Fixed(SP1));
            match edge {
                SeamEdge::Start => column![super::card::seam(look), clear],
                SeamEdge::End => column![clear, super::card::seam(look)],
            }
        }
        .width(Length::Fill)
        .height(Length::Fixed(5.0))
        .into(),
    };
    super::button::tip_on(
        look,
        mouse_area(strip)
            .on_press(on_start)
            .on_release(on_end)
            .interaction(match axis {
                SplitAxis::Vertical => iced::mouse::Interaction::ResizingHorizontally,
                SplitAxis::Horizontal => iced::mouse::Interaction::ResizingVertically,
            }),
        label,
    )
}
