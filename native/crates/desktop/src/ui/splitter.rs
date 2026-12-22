//! A horizontal divider that resizes the panes above and below it.

use super::look::Look;
use iced::widget::slider;
use iced::{Background, Border, Element, Length, Pixels};

/// A draggable divider for a vertical pair of panes, measured in pixels.
pub fn splitter<'a, M: Clone + 'a>(
    look: &Look,
    height: f32,
    on_change: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    slider(90.0..=680.0, height.clamp(90.0, 680.0), on_change)
        .step(24.0_f32)
        .width(Length::Fill)
        .height(Pixels(12.0))
        .style(move |_, status| {
            let active = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
            slider::Style {
                rail: slider::Rail {
                    backgrounds: (Background::Color(look.line), Background::Color(look.line)),
                    width: 2.0,
                    border: Border::default(),
                },
                handle: slider::Handle {
                    shape: slider::HandleShape::Rectangle {
                        width: 36,
                        border_radius: 2.0.into(),
                    },
                    background: Background::Color(if active {
                        look.accent_ink
                    } else {
                        look.line_strong
                    }),
                    border_width: 0.0,
                    border_color: look.line_strong,
                },
            }
        })
        .into()
}
