//! One line of a unified diff, with its two line numbers and the button that comments on it.

use super::icons;
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::widget::text::Wrapping;
use iced::widget::{container, row, Space};
use iced::{Background, Element, Length};

/// Whether a line was added, removed or left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffMark {
    Same,
    Added,
    Removed,
}

const NUMBER: f32 = 40.0;

/// A diff line. Long code wraps, so nothing is cut. `comment` puts a button on changed lines.
pub fn diff_line<'a, M: Clone + 'a>(
    look: &Look,
    mark: DiffMark,
    old: Option<u64>,
    new: Option<u64>,
    text: &str,
    comment: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let number = |value: Option<u64>| {
        container(line(
            &look,
            Role::MonoSm,
            Ink::Text3,
            value.map(|value| value.to_string()).unwrap_or_default(),
        ))
        .width(Length::Fixed(NUMBER))
    };
    let button: Element<'a, M> = match comment {
        Some(message) => super::icon_btn(
            &look,
            icons::PLUS,
            "Comment on this line",
            super::IconSize::Sm,
            false,
            Some(message),
        ),
        None => Space::new().width(Length::Fixed(H_SM)).into(),
    };
    let (sign, fill) = match mark {
        DiffMark::Added => ("+", Some(look.done_soft)),
        DiffMark::Removed => ("−", Some(look.danger_soft)),
        DiffMark::Same => (" ", None),
    };
    let code = super::typo::t(&look, Role::MonoSm, format!("{sign} {text}"))
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill);
    container(
        row![number(old), number(new), button, code]
            .spacing(SP1)
            .align_y(iced::Alignment::Center),
    )
    .width(Length::Fill)
    .padding([0.0, SP1])
    .style(move |_| container::Style {
        background: fill.map(Background::Color),
        ..container::Style::default()
    })
    .into()
}
