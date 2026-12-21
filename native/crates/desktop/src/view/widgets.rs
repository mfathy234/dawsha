//! Shared surfaces used by views that have not yet moved to the design system.

use iced::widget::container;
use iced::{Background, Border, Color};

pub(super) fn surface(color: Color, border: Option<Border>) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: border.unwrap_or_default(),
        ..container::Style::default()
    }
}
