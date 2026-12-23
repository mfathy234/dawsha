//! The pieces of the command palette and the shortcut lists: key caps, the borderless search
//! field, the floating panel, rows with their matched letters and the recording button.

use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{self, Role};
use iced::alignment::Vertical;
use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{container, rich_text, row, scrollable, span, text_input, Id};
use iced::{Background, Border, Element, Length, Padding};

/// What a key is called on its cap.
fn cap_word(key: &str) -> &str {
    match key {
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        other => other,
    }
}

fn cap<'a, M: 'a>(look: &Look, word: &str) -> Element<'a, M> {
    let look = *look;
    let label = typo::line(&look, Role::MonoSm, Ink::Text3, cap_word(word).to_string());
    let face = container(label)
        .height(Length::Fixed(H_XS - 1.0))
        .padding(Padding::from([0.0, SP1 + 1.0]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.surface)),
            border: Border {
                color: look.line_strong,
                width: 1.0,
                radius: R_MICRO.into(),
            },
            ..container::Style::default()
        });
    container(face)
        .padding(Padding {
            bottom: 1.0,
            ..Padding::ZERO
        })
        .style(move |_| container::Style {
            background: Some(Background::Color(look.line_strong)),
            border: Border {
                radius: R_MICRO.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The caps of a shortcut, one per key.
pub fn keycaps<'a, M: 'a>(look: &Look, keys: &str) -> Element<'a, M> {
    keys.split('+')
        .fold(row![].spacing(SP1), |caps, word| caps.push(cap(look, word)))
        .into()
}

/// The width the caps of a shortcut take.
pub fn keycaps_width(keys: &str) -> f32 {
    keys.split('+')
        .map(|word| {
            let text = typo::text_width(cap_word(word), Role::MonoSm, None);
            (text + 2.0 * (SP1 + 1.0)).max(H_XS) + SP1
        })
        .sum()
}

/// A title with its matched characters in the accent colour. `indexes` count characters.
pub fn matched<'a, M: Clone + 'a>(look: &Look, title: &str, indexes: &[usize]) -> Element<'a, M> {
    let (size, line, font) = Role::Body.metrics();
    let arabic = title
        .chars()
        .any(|c| ('\u{0600}'..='\u{08ff}').contains(&c));
    let font = if arabic { super::fonts::arabic() } else { font };
    let strong = if arabic {
        font
    } else {
        super::fonts::ui_medium()
    };
    let mut parts: Vec<(String, bool)> = Vec::new();
    for (at, character) in title.chars().enumerate() {
        let hit = indexes.binary_search(&at).is_ok();
        match parts.last_mut() {
            Some((part, was)) if *was == hit => part.push(character),
            _ => parts.push((character.to_string(), hit)),
        }
    }
    // A title stays left to right when an Arabic name follows its number.
    let mark = std::iter::once(("\u{200E}".to_string(), false));
    let spans: Vec<iced::widget::text::Span<'a, ()>> = mark
        .chain(parts)
        .map(|(part, hit)| {
            let color = if hit { look.accent_ink } else { look.p.text };
            span(part)
                .color(color)
                .font(if hit { strong } else { font })
        })
        .collect();
    rich_text(spans)
        .size(size)
        .line_height(LineHeight::Absolute(line.into()))
        .wrapping(Wrapping::None)
        .into()
}

/// The palette's large text field, without a box of its own.
pub fn search_input<'a, M: Clone + 'a>(
    look: &Look,
    placeholder: &str,
    value: &str,
    id: Id,
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (_, line, font) = Role::Body.metrics();
    let font = if value
        .chars()
        .any(|c| ('\u{0600}'..='\u{08ff}').contains(&c))
    {
        super::fonts::arabic()
    } else {
        font
    };
    text_input(placeholder, value)
        .id(id)
        .on_input(on_input)
        .size(Role::SectionTitle.metrics().0)
        .font(font)
        .line_height(LineHeight::Absolute(line.into()))
        .padding(Padding::from([SP2, SP2]))
        .width(Length::Fill)
        .style(move |_, _| text_input::Style {
            background: Background::Color(iced::Color::TRANSPARENT),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            icon: look.p.text3,
            placeholder: look.p.text3,
            value: look.p.text,
            selection: alpha(look.p.accent, 35.0),
        })
        .into()
}

/// The floating panel the palette sits in.
pub fn panel<'a, M: 'a>(
    look: &Look,
    width: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fixed(width))
        .padding(1)
        .style(move |_| super::card::overlay_style(&look, R_POP))
        .into()
}

/// The face of a result row, raised when chosen.
pub fn result_face<'a, M: 'a>(
    look: &Look,
    chosen: bool,
    height: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let face = container(content)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding(Padding::from([0.0, SP3]))
        .align_y(Vertical::Center)
        .clip(true)
        .style(move |_| container::Style {
            background: chosen.then_some(Background::Color(look.p.raised)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    container(face).padding(Padding::from([0.0, SP2])).into()
}

const KEY_BUTTON: f32 = 160.0;

/// The button that shows a command's `keys` and records new ones. It grows for a long combination.
pub fn key_button<'a, M: Clone + 'a>(
    look: &Look,
    keys: &str,
    content: impl Into<Element<'a, M>>,
    recording: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = container(content)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .align_y(Vertical::Center);
    super::press::press(face)
        .width(Length::Fixed(
            KEY_BUTTON.max(keycaps_width(keys) + 2.0 * SP2),
        ))
        .height(Length::Fixed(H_MD))
        .padding(Padding::from([0.0, SP2]))
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            iced::widget::button::Style {
                background: Some(Background::Color(if recording {
                    look.accent_soft
                } else if hovered {
                    look.hover
                } else {
                    iced::Color::TRANSPARENT
                })),
                text_color: look.p.text,
                border: Border {
                    color: if recording {
                        look.p.accent
                    } else {
                        iced::Color::TRANSPARENT
                    },
                    width: 1.0,
                    radius: R_CONTROL.into(),
                },
                ..iced::widget::button::Style::default()
            }
        })
        .into()
}

/// Over and under the words of a shortcut row, so one line of them stands in a 32 px row.
const KEY_ROW_PAD: f32 = 6.0;

/// A command and what stands at its end. Pressing anywhere on it records new keys.
pub fn key_row<'a, M: Clone + 'a>(
    look: &Look,
    title: &str,
    end: impl Into<Element<'a, M>>,
    recording: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let words = typo::tc(&look, Role::Body, Ink::Text, title.to_string());
    let face = row![container(words).width(Length::Fill), end.into()]
        .spacing(SP3)
        .align_y(Vertical::Center);
    let press = super::press::press(face)
        .width(Length::Fill)
        .padding(Padding::from([KEY_ROW_PAD, SP3]))
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            let ground = if recording {
                Some(look.accent_soft)
            } else {
                hovered.then_some(look.hover)
            };
            iced::widget::button::Style {
                background: ground.map(Background::Color),
                text_color: look.p.text,
                border: Border {
                    radius: R_TILE.into(),
                    ..Border::default()
                },
                ..iced::widget::button::Style::default()
            }
        });
    container(press).padding(Padding::from([SP_H, SP1])).into()
}

/// A list with a fixed id that reports where it is scrolled to.
pub fn result_list<'a, M: 'a>(
    look: &Look,
    id: Id,
    content: impl Into<Element<'a, M>>,
    on_scroll: impl Fn(scrollable::Viewport) -> M + 'a,
) -> Element<'a, M> {
    super::layout::scroll_listed(look, id, content, on_scroll)
}
