//! The surfaces of the New session and Relay dialogs, the setup guide and the tour.

use super::look::{alpha, Look};
use super::tokens::*;
use iced::widget::{button, container, row, Space};
use iced::{Background, Border, Color, Element, Length};

/// A choice in a list or a grid: tinted and edged when it is the chosen one. A `flat` one has no
/// surface until then, and with no message it cannot be picked.
pub fn choice_card<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    chosen: bool,
    flat: bool,
    on_press: Option<M>,
) -> super::press::Press<'a, M> {
    let look = *look;
    super::press::press(content.into())
        .hug()
        .width(Length::Fill)
        .padding([SP2, SP3])
        .on_press_maybe(on_press)
        .style(move |_, status| {
            let background = if chosen {
                alpha(look.p.accent, 10.0)
            } else if status == button::Status::Hovered {
                look.hover
            } else if flat {
                Color::TRANSPARENT
            } else {
                look.p.raised
            };
            button::Style {
                background: Some(Background::Color(background)),
                text_color: look.p.text,
                border: Border {
                    color: if chosen {
                        alpha(look.p.accent, 55.0)
                    } else if flat {
                        Color::TRANSPARENT
                    } else {
                        look.ring
                    },
                    width: 1.0,
                    radius: R_CONTROL.into(),
                },
                ..button::Style::default()
            }
        })
}

/// A recessed block inside a dialog.
pub fn inset<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.well;
    container(content)
        .width(Length::Fill)
        .padding(SP3)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_CARD.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A dialog surface with no padding of its own, for dialogs split by seams.
pub fn dialog_shell<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .max_width(width)
        .style(move |_| super::card::dialog_style(&look))
        .into()
}

/// The nearly opaque ground the setup guide stands on.
pub fn cover<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let ground = alpha(look.p.bg, 96.0);
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(ground)),
            ..container::Style::default()
        })
}

/// A bar of `steps` equal parts, filled up to and including `at`.
pub fn step_bar<'a, M: 'a>(look: &Look, at: usize, steps: usize) -> Element<'a, M> {
    let mut bar = row![].spacing(SP1);
    for step in 0..steps {
        let color = if step <= at {
            look.p.accent
        } else {
            look.fill_neutral
        };
        bar = bar.push(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fixed(3.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    ..container::Style::default()
                }),
        );
    }
    bar.into()
}
