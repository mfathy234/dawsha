//! The HTTP workspace's buttons: method picker, Send, drop-down and quiet bar buttons.

use super::http_kit::{face, hue, method_hue};
use super::icons::{self, Icon};
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::font::Weight;
use iced::widget::{row, Space};
use iced::{Color, Element, Font, Length, Padding};

/// The request's method picker: a raised pill with a faint ring.
pub fn method_button<'a, M: Clone + 'a>(look: &Look, method: &str, on_press: M) -> Element<'a, M> {
    let face_of = medium_mono();
    let content = row![
        line(look, Role::MonoSm, Ink::Text, method.to_owned())
            .font(face_of)
            .color(hue(look, method_hue(method))),
        Space::new().width(Length::Fill),
        super::icon_sized(icons::CHEVRON_DOWN, 12.0, alpha(look.p.text, 70.0)),
    ]
    .spacing(6)
    .align_y(Vertical::Center);
    let words = super::typo::text_width(method, Role::MonoSm, Some(face_of));
    let wide = (words + 6.0 + 12.0 + 2.0 * METHOD_SIDE).ceil().max(84.0);
    face(
        content,
        Length::Fixed(34.0),
        Padding::from([0.0, METHOD_SIDE]),
        Some(on_press),
        (look.p.raised, look.p.pop),
        Radius::from(R_PILL),
        look.seam,
    )
    .width(Length::Fixed(wide))
    .into()
}

const METHOD_SIDE: f32 = 14.0;

fn medium_mono() -> Font {
    Font {
        weight: Weight::Medium,
        ..super::fonts::mono()
    }
}

/// The accent pill that sends, with its key beside the word.
pub fn send_button<'a, M: Clone + 'a>(
    look: &Look,
    label: &'static str,
    key: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let ink = look.p.on_accent;
    let mut content = row![line(look, Role::Label, Ink::Text, label).color(ink)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    if !key.is_empty() {
        content = content
            .push(line(look, Role::MonoSm, Ink::Text, crate::shortcuts::shown(key)).color(ink));
    }
    face(
        content,
        Length::Fixed(34.0),
        Padding::from([0.0, 18.0]),
        Some(on_press),
        (look.p.accent, look.accent_hover),
        Radius::from(R_PILL),
        Color::TRANSPARENT,
    )
    .into()
}

/// A ringed pill that opens a menu, with an optional icon and a chevron.
pub fn drop_button<'a, M: Clone + 'a>(
    look: &Look,
    icon: Option<Icon>,
    label: impl Into<String>,
    width: Length,
    on_press: M,
) -> Element<'a, M> {
    let mut content = row![].spacing(6).align_y(Vertical::Center);
    if let Some(icon) = icon {
        content = content.push(super::icon_sized(icon, ICON_SM, look.p.text2));
    }
    content = content.push(line(look, Role::Body, Ink::Text, label.into()));
    if width != Length::Shrink {
        content = content.push(Space::new().width(Length::Fill));
    }
    content = content.push(super::icon_sized(icons::CHEVRON_DOWN, 12.0, look.p.text3));
    face(
        content,
        Length::Fixed(30.0),
        Padding::from([0.0, SP3]),
        Some(on_press),
        (Color::TRANSPARENT, look.hover),
        Radius::from(R_PILL),
        look.line,
    )
    .width(width)
    .into()
}

/// A quiet text button of a bar: optional icon, words and an optional key hint.
pub fn quiet<'a, M: Clone + 'a>(
    look: &Look,
    icon: Option<Icon>,
    label: impl Into<String>,
    key: Option<&'static str>,
    on: bool,
    on_press: M,
) -> Element<'a, M> {
    let ink = if on { look.p.text } else { look.p.text2 };
    let mut content = row![].spacing(6).align_y(Vertical::Center);
    if let Some(icon) = icon {
        content = content.push(super::icon_sized(icon, 13.0, ink));
    }
    content = content.push(line(look, Role::Secondary, Ink::Text, label.into()).color(ink));
    if let Some(key) = key {
        content = content.push(
            line(
                look,
                Role::Caption,
                Ink::Text3,
                crate::shortcuts::shown(key),
            )
            .font(super::fonts::mono()),
        );
    }
    face(
        content,
        Length::Fixed(24.0),
        Padding::from([0.0, SP2]),
        Some(on_press),
        (if on { look.hover } else { Color::TRANSPARENT }, look.hover),
        Radius::from(R_PILL),
        Color::TRANSPARENT,
    )
    .into()
}
