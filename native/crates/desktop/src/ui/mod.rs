//! Dawsha's design system for the native window: the tokens, typefaces, icons and components
//! every screen is built from. Screens use these instead of styling iced widgets themselves,
//! so the whole app follows one design and a change here reaches every screen.

pub mod fonts;
pub mod icons;
pub mod tokens;

use crate::theme::Palette;
use iced::widget::svg;
use iced::{Color, Element, Length};

/// An icon at its default size, tinted with `color`.
pub fn icon<'a, M: 'a>(icon: icons::Icon, color: Color) -> Element<'a, M> {
    icon_sized(icon, f32::from(icon.size), color)
}

/// An icon at `size` pixels, tinted with `color`.
pub fn icon_sized<'a, M: 'a>(icon: icons::Icon, size: f32, color: Color) -> Element<'a, M> {
    svg(icon.handle())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

/// An icon in the palette's secondary text colour, the usual colour for icons beside labels.
pub fn icon_muted<'a, M: 'a>(icon: icons::Icon, p: Palette) -> Element<'a, M> {
    self::icon(icon, p.text2)
}
