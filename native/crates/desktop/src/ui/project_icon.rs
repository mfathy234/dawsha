//! The tile a project is known by: its picture, its letters or a symbol, on its own colour.

use super::icons::{self, Icon};
use super::look::{alpha, Look};
use super::tokens::{R_BADGE, R_TAB, R_TILE};
use crate::project_picture::Picture;
use iced::widget::text::LineHeight;
use iced::widget::{container, image, text};
use iced::{Background, Border, Color, Element, Length};

/// The symbols a project can be given, by the name it is saved as.
pub const SYMBOLS: [(&str, Icon); 8] = [
    ("server", icons::SERVER),
    ("database", icons::DATABASE),
    ("grid", super::frame_icons::LAYOUT_GRID),
    ("code", icons::CODE),
    ("terminal", icons::TERMINAL),
    ("bolt", icons::BOLT),
    ("phone", icons::PHONE),
    ("palette", icons::PALETTE),
];

/// What a tile holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// One or two letters.
    Letters(String),
    /// One of [`SYMBOLS`].
    Symbol(Icon),
    /// A picture, which fills the tile.
    Picture(Picture),
}

/// A project's tile before it is given a size.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFace {
    /// Letters, a symbol or a picture.
    pub content: Content,
    /// The project's colour, as `0xrrggbb`.
    pub color: u32,
}

/// The symbol saved as `name`.
pub fn symbol(name: &str) -> Option<Icon> {
    SYMBOLS
        .iter()
        .find(|(saved, _)| *saved == name)
        .map(|(_, icon)| *icon)
}

fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

fn filled<'a, M: 'a>(
    inside: impl Into<Element<'a, M>>,
    size: f32,
    fill: Color,
    edge: Color,
    radius: iced::border::Radius,
) -> container::Container<'a, M> {
    container(inside)
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: if edge.a > 0.0 { 1.0 } else { 0.0 },
                radius,
            },
            ..container::Style::default()
        })
}

fn letters<'a, M: 'a>(letters: &str, size: f32, ink: Color) -> Element<'a, M> {
    let points = if size <= 24.0 {
        size * 0.475
    } else {
        size * 0.375
    };
    let arabic = letters
        .chars()
        .any(|c| ('\u{600}'..='\u{8ff}').contains(&c));
    // On Pixel the letters keep the one size they are sharp at.
    let points = match super::paper::stuff() {
        Some(super::paper::Stuff::Pixel) if !arabic => super::fonts::penned(points),
        Some(super::paper::Stuff::News) if !arabic => (size * 0.44).round(),
        _ => points,
    };
    let font = if arabic {
        iced::Font {
            weight: iced::font::Weight::Semibold,
            ..super::fonts::arabic()
        }
    } else if super::paper::sharp() {
        super::fonts::hand()
    } else {
        super::fonts::ui_semi()
    };
    text(letters.to_string())
        .size(points)
        .line_height(LineHeight::Relative(1.0))
        .shaping(text::Shaping::Advanced)
        .font(font)
        .color(ink)
        .into()
}

/// Its rounding, about a third of its side at every size.
fn corner(size: f32) -> f32 {
    if super::paper::sharp() {
        0.0
    } else if size <= 24.0 {
        R_BADGE
    } else if size <= 32.0 {
        R_TAB
    } else {
        R_TILE
    }
}

fn picture<'a, M: 'a>(look: &Look, shown: &Picture, size: f32, opacity: f32) -> Element<'a, M> {
    let small = size <= 24.0;
    let radius = corner(size);
    let pad = match (shown.plate, small) {
        (false, _) => 0.0,
        (true, true) => 2.0,
        (true, false) => 5.0,
    };
    let handle = if small { &shown.small } else { &shown.large };
    let drawn = image(handle.clone())
        .width(Length::Fixed(size - 2.0 * pad))
        .height(Length::Fixed(size - 2.0 * pad))
        .border_radius(if shown.plate { 0.0 } else { radius })
        .opacity(opacity);
    if !shown.plate {
        return drawn.into();
    }
    let edge = if look.light {
        alpha(look.line, opacity * 100.0)
    } else {
        Color::TRANSPARENT
    };
    let white = alpha(Color::WHITE, opacity * 100.0);
    filled(drawn, size, white, edge, radius.into()).into()
}

/// The tile of `face` at `size` pixels and `opacity`.
pub fn project_face<'a, M: 'a>(
    look: &Look,
    face: &ProjectFace,
    size: f32,
    opacity: f32,
) -> Element<'a, M> {
    let ink = alpha(Color::WHITE, opacity * 100.0);
    let inside = match &face.content {
        Content::Picture(shown) => return picture(look, shown, size, opacity),
        Content::Letters(typed) => letters(typed, size, ink),
        Content::Symbol(icon) => super::icon_sized(*icon, (size * 0.6).round(), ink),
    };
    let radius = look.tile_corner(corner(size));
    let fill = alpha(rgb(face.color), opacity * 100.0);
    filled(inside, size, fill, Color::TRANSPARENT, radius).into()
}

/// One symbol of the icon dialog; the chosen one stands on the project's colour.
pub fn symbol_choice<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    color: u32,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let (ink, fill) = if chosen {
        (Color::WHITE, rgb(color))
    } else {
        (look.p.text, Color::TRANSPARENT)
    };
    let hover = look.hover;
    super::press::press(
        container(super::icon_sized(icon, 20.0, ink))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(36.0))
    .height(Length::Fixed(36.0))
    .padding(0)
    .on_press(on_press)
    .style(move |_, status| {
        let over = matches!(status, iced::widget::button::Status::Hovered);
        iced::widget::button::Style {
            background: Some(Background::Color(if over && !chosen {
                hover
            } else {
                fill
            })),
            border: Border {
                radius: R_TILE.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}
