//! A compact drop-down for choosing one of a list: the Board's filters and the review page.

use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::widget::{container, overlay::menu, pick_list, stack};
use iced::{Background, Border, Element, Length, Padding, Pixels};

/// The widest a compact picker or its list gets.
const MENU_MAX: f32 = 320.0;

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

/// Makes a drop-down a Tab stop on which Left and Right step through the choices, since iced
/// can open its list only with the pointer.
pub(super) fn keyed<'a, M: 'a>(
    list: impl Into<Element<'a, M>>,
    values: Vec<String>,
    selected: &str,
    on_pick: std::rc::Rc<dyn Fn(String) -> M + 'a>,
) -> Element<'a, M> {
    let at = values.iter().position(|value| value == selected);
    super::focus::stop(list)
        .step(move |by| {
            let next = match at {
                Some(at) => at.checked_add_signed(isize::from(by)),
                None => Some(0),
            };
            next.and_then(|next| values.get(next))
                .map(|value| on_pick(value.clone()))
                .into_iter()
                .collect()
        })
        .into()
}

/// A picker 28 px high, as wide as its words, showing the choice whose value is `selected`.
pub fn picker<'a, M: Clone + 'a>(
    look: &Look,
    choices: Vec<Choice>,
    selected: &str,
    on_pick: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    sized(look, choices, selected, Length::Shrink, on_pick)
}

fn sized<'a, M: Clone + 'a>(
    look: &Look,
    choices: Vec<Choice>,
    selected: &str,
    width: impl Into<Length>,
    on_pick: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let width = width.into();
    let look = *look;
    let (size, line, font) = Role::Body.metrics();
    let current = choices.iter().find(|item| item.value == selected).cloned();
    let ink = look.p.text2;
    let values = choices.iter().map(|item| item.value.clone()).collect();
    let on_pick: std::rc::Rc<dyn Fn(String) -> M + 'a> = std::rc::Rc::new(on_pick);
    let by_key = on_pick.clone();
    let list = pick_list(choices, current, move |choice: Choice| {
        on_pick(choice.value)
    })
    .width(width)
    .handle(pick_list::Handle::None)
    .padding(Padding {
        top: (H_MD - line) / 2.0,
        bottom: (H_MD - line) / 2.0,
        left: SP3,
        right: SP3 + ICON_SM + SP1,
    })
    .text_size(Pixels(size))
    .text_line_height(iced::widget::text::LineHeight::Absolute(Pixels(line)))
    .font(font)
    .style(move |_, status| pick_list::Style {
        text_color: look.p.text,
        placeholder_color: look.p.text3,
        handle_color: look.p.text2,
        background: Background::Color(match status {
            pick_list::Status::Active => iced::Color::TRANSPARENT,
            _ => look.hover,
        }),
        border: Border {
            radius: R_CONTROL.into(),
            ..Border::default()
        },
    })
    .menu_style(move |_| menu::Style {
        text_color: look.p.text,
        background: Background::Color(look.p.pop),
        border: super::card::floating_edge(&look, R_CONTROL),
        selected_text_color: if look.sharp() {
            look.p.on_accent
        } else {
            look.p.text
        },
        selected_background: Background::Color(look.chosen_colors().0),
        shadow: iced::Shadow::default(),
    });
    // Dawsha 1's chevron, drawn over the list: the press goes through it.
    let chevron = container(super::icon_sized(super::icons::CHEVRON_DOWN, ICON_SM, ink))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Center)
        .padding(Padding {
            right: SP3,
            ..Padding::ZERO
        });
    let list = keyed(list, values, selected, by_key);
    stack![list, chevron].width(width).into()
}

/// [`picker`] as wide as the words of the choice it shows, not of its longest one. The list still opens wide
/// enough to read every choice.
pub fn compact_picker<'a, M: Clone + 'a>(
    look: &Look,
    choices: Vec<Choice>,
    selected: &str,
    on_pick: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let words =
        |label: &str| super::text_width(label, Role::Body, None).ceil() + SP3 * 2.0 + ICON_SM + SP1;
    let longest = choices
        .iter()
        .map(|choice| words(&choice.label))
        .fold(0.0, f32::max)
        .min(MENU_MAX);
    let shown = choices
        .iter()
        .find(|item| item.value == selected)
        .map_or(0.0, |item| words(&item.label))
        .min(MENU_MAX);
    super::dropdown::wide_menu(sized(look, choices, selected, shown, on_pick), longest)
}

/// The boxed form of [`picker`]: a well with an edge, `width` wide and 30 px high, the chevron at its end.
pub fn select_field<'a, M: Clone + 'a>(
    look: &Look,
    choices: Vec<Choice>,
    selected: &str,
    width: f32,
    on_pick: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, line, font) = Role::Body.metrics();
    let current = choices.iter().find(|item| item.value == selected).cloned();
    let values = choices.iter().map(|item| item.value.clone()).collect();
    let on_pick: std::rc::Rc<dyn Fn(String) -> M + 'a> = std::rc::Rc::new(on_pick);
    let by_key = on_pick.clone();
    let list = pick_list(choices, current, move |choice: Choice| {
        on_pick(choice.value)
    })
    .width(Length::Fixed(width))
    .handle(pick_list::Handle::None)
    .padding(Padding {
        top: (30.0 - line) / 2.0,
        bottom: (30.0 - line) / 2.0,
        left: SP3,
        right: SP3 + ICON_SM + SP1,
    })
    .text_size(Pixels(size))
    .text_line_height(iced::widget::text::LineHeight::Absolute(Pixels(line)))
    .font(font)
    .style(move |_, status| pick_list::Style {
        text_color: look.p.text,
        placeholder_color: look.p.text3,
        handle_color: look.p.text2,
        background: Background::Color(match status {
            pick_list::Status::Active => look.p.well,
            _ => super::look::mix(look.p.text, look.p.well, 7.0),
        }),
        border: if look.sharp() {
            look.outlined(R_CONTROL)
        } else {
            Border {
                color: look.field_ring,
                width: 1.0,
                radius: R_CONTROL.into(),
            }
        },
    })
    .menu_style(move |_| menu::Style {
        text_color: look.p.text,
        background: Background::Color(look.p.pop),
        border: super::card::floating_edge(&look, R_CONTROL),
        selected_text_color: if look.sharp() {
            look.p.on_accent
        } else {
            look.p.text
        },
        selected_background: Background::Color(look.chosen_colors().0),
        shadow: iced::Shadow::default(),
    });
    let chevron = container(super::icon_sized(
        super::icons::CHEVRON_DOWN,
        ICON_SM,
        look.p.text2,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Right)
    .align_y(iced::alignment::Vertical::Center)
    .padding(Padding {
        right: SP3,
        ..Padding::ZERO
    });
    let list = keyed(list, values, selected, by_key);
    container(stack![list, chevron])
        .width(Length::Fixed(width))
        .into()
}
