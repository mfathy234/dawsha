//! A themed seek slider for replay controls.

use super::look::Look;
use iced::widget::slider::{Handle, HandleShape, Rail, Style};
use iced::widget::{button, container, row, slider, stack, Slider, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

const HANDLE: f32 = 8.0;
const DOT: f32 = 8.0;
const PORTIONS: u16 = 1_000;

/// A keyboard-accessible slider that also supports pointer dragging.
pub fn seek<'a, M: Clone + 'a>(
    look: &Look,
    position: f64,
    total: f64,
    on_change: impl Fn(f64) -> M + 'a,
) -> Slider<'a, f64, M> {
    let look = *look;
    slider(
        0.0..=total.max(1.0),
        position.clamp(0.0, total.max(1.0)),
        on_change,
    )
    .step(1.0)
    .style(move |_, _| Style {
        rail: Rail {
            backgrounds: (
                Background::Color(look.p.accent),
                Background::Color(look.line),
            ),
            width: 6.0,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 3.0.into(),
            },
        },
        handle: Handle {
            shape: HandleShape::Circle { radius: HANDLE },
            background: Background::Color(look.p.accent),
            border_color: look.p.surface,
            border_width: 2.0,
        },
    })
}

/// An element view of [`seek`].
pub fn seek_element<'a, M: Clone + 'a>(
    look: &Look,
    position: f64,
    total: f64,
    on_change: impl Fn(f64) -> M + 'a,
) -> Element<'a, M> {
    seek(look, position, total, on_change).into()
}

/// A place marked above the slider.
pub struct SeekMarker<M> {
    /// Where it stands, from zero to one.
    pub share: f64,
    /// Its colour.
    pub color: Color,
    /// What it is, shown on hover.
    pub tip: String,
    /// Sent when it is clicked.
    pub on_press: M,
}

/// The row of marker dots that lines up with the travel of the slider's handle.
pub fn seek_markers<'a, M: Clone + 'a>(look: &Look, markers: Vec<SeekMarker<M>>) -> Element<'a, M> {
    let layers = markers.into_iter().map(|marker| {
        let before = portion(marker.share);
        let color = marker.color;
        let dot = super::press::press(Space::new())
            .ring(DOT / 2.0)
            .width(DOT)
            .height(DOT)
            .padding(0)
            .on_press(marker.on_press)
            .style(move |_, _| button::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: (DOT / 2.0).into(),
                    ..Border::default()
                },
                ..button::Style::default()
            });
        row![
            Space::new().width(Length::FillPortion(before)),
            super::tip_on(look, dot, marker.tip),
            Space::new().width(Length::FillPortion(PORTIONS + 2 - before)),
        ]
        .into()
    });
    container(stack(layers).width(Length::Fill))
        .padding(Padding::from([0.0, HANDLE - DOT / 2.0]))
        .height(DOT)
        .into()
}

fn portion(share: f64) -> u16 {
    let share = share.clamp(0.0, 1.0);
    // The clamp keeps the rounded value between one and PORTIONS plus one.
    (share * f64::from(PORTIONS)).round() as u16 + 1
}
