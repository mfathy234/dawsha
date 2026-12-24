//! A notice in the bottom-right corner whose words need the full width: at most two lines, the actions below them.

use super::look::Look;
use super::tokens::*;
use super::typo::{clamp_lines, t, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

/// How wide the notice is where there is room.
const WIDTH: f32 = 420.0;
const GAP: f32 = 10.0;
/// The small close button's side.
const CLOSE: f32 = 24.0;

/// An information notice: an icon and the words with a close button, then the actions at the right.
pub fn notice<'a, M: Clone + 'a>(
    look: &Look,
    message: &str,
    actions: Vec<Element<'a, M>>,
    on_close: M,
) -> Element<'a, M> {
    let words = WIDTH - 2.0 * SP4 - ICON_MD - CLOSE - 2.0 * GAP;
    let top = row![
        container(super::icon_sized(
            super::icons::CIRCLE_CHECK,
            ICON_MD,
            look.accent_ink
        ))
        .padding(Padding::ZERO.top((20.0 - ICON_MD) / 2.0)),
        container(t(
            look,
            Role::Body,
            clamp_lines(message, Role::Body, words, 2)
        ))
        .width(Length::Fill),
        super::button::icon_btn(
            look,
            super::icons::CLOSE,
            "Dismiss",
            super::button::IconSize::Sm,
            false,
            Some(on_close),
        ),
    ]
    .spacing(GAP);
    let mut buttons = row![Space::new().width(Length::Fill)].spacing(SP2);
    for action in actions {
        buttons = buttons.push(action);
    }
    let look = *look;
    let card = container(column![top, buttons].spacing(SP2))
        .width(Length::Fill)
        .max_width(WIDTH)
        .padding(Padding::from([SP3, SP4]))
        .style(move |_| super::card::overlay_style(&look, R_CARD));
    container(super::enter::enter(
        card,
        super::motion::ARRIVE_RISE,
        super::motion::ARRIVE,
    ))
    .padding(SP4)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Horizontal::Right)
    .align_y(Vertical::Bottom)
    .into()
}
