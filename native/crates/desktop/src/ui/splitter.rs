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

/// A five pixel drag strip with a one pixel seam and the matching resize cursor.
pub fn splitter<'a, M: Clone + 'a>(
    look: &Look,
    axis: SplitAxis,
    label: &'static str,
    on_start: M,
    on_end: M,
) -> Element<'a, M> {
    let strip: Element<'a, M> = match axis {
        SplitAxis::Vertical => row![
            Space::new().width(Length::Fixed(SP1)),
            super::card::seam_v(look),
            Space::new().width(Length::Fixed(SP1)),
        ]
        .width(Length::Fixed(5.0))
        .height(Length::Fill)
        .into(),
        SplitAxis::Horizontal => column![
            Space::new().height(Length::Fixed(SP_H)),
            super::card::seam(look),
            Space::new().height(Length::Fixed(SP_H)),
        ]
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
