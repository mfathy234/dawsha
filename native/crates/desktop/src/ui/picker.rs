//! A compact drop-down for choosing one of a list: the Board's filters and the review page.

use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::widget::{overlay::menu, pick_list};
use iced::{Background, Border, Element, Length, Padding, Pixels};

/// One choice: the value sent and the words shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label)
    }
}

/// A picker 28 px high, `width` wide, showing the choice whose value is `selected`.
pub fn picker<'a, M: Clone + 'a>(
    look: &Look,
    choices: Vec<Choice>,
    selected: &str,
    width: f32,
    on_pick: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, line, font) = Role::Body.metrics();
    let current = choices.iter().find(|item| item.value == selected).cloned();
    pick_list(choices, current, move |choice: Choice| {
        on_pick(choice.value)
    })
    .width(Length::Fixed(width))
    .padding(Padding::from([(H_MD - line) / 2.0, SP3]))
    .text_size(Pixels(size))
    .text_line_height(iced::widget::text::LineHeight::Absolute(Pixels(line)))
    .font(font)
    .style(move |_, status| pick_list::Style {
        text_color: look.p.text,
        placeholder_color: look.p.text3,
        handle_color: look.p.text2,
        background: Background::Color(match status {
            pick_list::Status::Active => look.p.surface,
            _ => look.hover,
        }),
        border: Border {
            color: look.line,
            width: 1.0,
            radius: R_CONTROL.into(),
        },
    })
    .menu_style(move |_| menu::Style {
        text_color: look.p.text,
        background: Background::Color(look.p.pop),
        border: Border {
            color: look.line_strong,
            width: 1.0,
            radius: R_CONTROL.into(),
        },
        selected_text_color: look.p.text,
        selected_background: Background::Color(look.accent_soft),
        shadow: iced::Shadow::default(),
    })
    .into()
}
