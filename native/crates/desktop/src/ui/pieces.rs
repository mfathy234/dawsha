//! Small pieces of the Tools pages: rounded cards, state pills, choices, tinted rows and marked
//! text.

use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{plain, Role};
use super::well::{ground_color, ring, Ground, AREA_LINE, AREA_SIZE};
use iced::alignment::Vertical;
use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{container, rich_text, row, span, text};
use iced::{Background, Border, Color, Element, Font, Length, Padding, Shadow, Vector};

/// A raised card with a hairline edge, `radius` round, padded 12 by 16.
pub fn surface_card<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    radius: f32,
) -> container::Container<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP3, SP4]))
        .style(move |_| {
            let mut style = super::card::card_style(&look);
            style.border.radius = radius.into();
            style.shadow = Shadow {
                color: alpha(look.shadow, if look.light { 10.0 } else { 18.0 }),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 16.0,
            };
            style
        })
}

/// A surface block with card corners and no edge.
pub fn flat_card<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let fill = look.p.surface;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP3, SP4]))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_CARD.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

/// A well-coloured block with `radius` corners, no edge and no padding of its own.
pub fn well_card<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    radius: f32,
) -> container::Container<'a, M> {
    let fill = look.p.well;
    container(content)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

/// A well-coloured block with the field ring around it, for a box that only shows text.
pub fn framed<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let fill = look.p.well;
    let edge = ring(look);
    container(content)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: 1.0,
                radius: R_TILE.into(),
            },
            ..container::Style::default()
        })
}

/// The colour of a state pill or a changed row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    /// Neither good nor bad.
    Plain,
    /// Good, or an added line.
    Good,
    /// Bad, or a removed line.
    Bad,
    /// Worth a look.
    Wait,
}

/// A 24 px pill saying how something stands.
pub fn pill<'a, M: 'a>(
    look: &Look,
    tint: Tint,
    label: impl Into<String>,
    mono: bool,
) -> Element<'a, M> {
    let (fill, ink) = match tint {
        Tint::Plain => (look.fill_neutral, look.p.text2),
        Tint::Good => (look.accent_soft, look.accent_ink),
        Tint::Bad => (look.danger_soft, look.p.err),
        Tint::Wait => (look.needs_soft, look.needs_ink),
    };
    let mut words = plain(if mono { Role::MonoSm } else { Role::Label }, label.into());
    words = words.color(ink).wrapping(Wrapping::Word);
    container(words)
        .padding(Padding::from([SP1, SP3]))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_TILE.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// One row of a table, washed green or red when its line was added or removed.
pub fn band<'a, M: 'a>(
    look: &Look,
    tint: Tint,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = match tint {
        Tint::Good => alpha(look.accent_ink, 14.0),
        Tint::Bad => alpha(look.p.err, 14.0),
        Tint::Wait => alpha(look.needs_ink, 14.0),
        Tint::Plain => Color::TRANSPARENT,
    };
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([0.0, SP3]))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        })
        .into()
}

/// How a small choice is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceStyle {
    /// A soft track with 24 px choices.
    Soft,
    /// A hairline track with 26 px choices.
    Framed,
    /// [`ChoiceStyle::Framed`] stretched over its row, each choice the same width.
    Wide,
}

/// Two to four words of which one is on, filled with the accent.
pub fn choice<'a, M: Clone + 'a>(
    look: &Look,
    style: ChoiceStyle,
    items: Vec<(&'a str, bool, M)>,
) -> Element<'a, M> {
    let look = *look;
    let (height, pad) = match style {
        ChoiceStyle::Soft => (H_SM, 2.0),
        _ => (26.0, 3.0),
    };
    let mut track = row![].spacing(SP_H);
    for (label, on, message) in items {
        let face = container(plain(Role::Label, label))
            .height(Length::Fill)
            .align_y(Vertical::Center);
        let face = if style == ChoiceStyle::Wide {
            face.center_x(Length::Fill)
        } else {
            face.padding(Padding::from([0.0, 10.0]))
        };
        let width = if style == ChoiceStyle::Wide {
            Length::Fill
        } else {
            Length::Shrink
        };
        track = track.push(
            super::press::press(face)
                .width(width)
                .height(Length::Fixed(height))
                .padding(0)
                .on_press(message)
                .style(move |_, status| {
                    use iced::widget::button::Status::{Hovered, Pressed};
                    let (bg, ink) = match (on, status) {
                        (true, _) => (look.p.accent, look.p.on_accent),
                        (false, Hovered) => (look.hover, look.p.text),
                        (false, Pressed) => (look.press, look.p.text),
                        _ => (Color::TRANSPARENT, look.p.text3),
                    };
                    iced::widget::button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: ink,
                        border: Border {
                            radius: R_PILL.into(),
                            ..Border::default()
                        },
                        ..iced::widget::button::Style::default()
                    }
                }),
        );
    }
    let (fill, edge) = match style {
        ChoiceStyle::Soft => (alpha(look.p.text, 6.0), Color::TRANSPARENT),
        _ => (look.p.surface, look.line),
    };
    let mut shell = container(track)
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: 1.0,
                radius: R_PILL.into(),
            },
            ..container::Style::default()
        });
    if style == ChoiceStyle::Wide {
        shell = shell.width(Length::Fill);
    }
    shell.into()
}

/// A one-letter switch such as a regex flag.
pub fn flag<'a, M: Clone + 'a>(
    look: &Look,
    letter: &'a str,
    tip: &'a str,
    on: bool,
    message: M,
) -> Element<'a, M> {
    let look = *look;
    let face = container(plain(Role::MonoSm, letter))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(26.0))
        .padding(0)
        .on_press(message)
        .style(move |_, status| {
            let hovered = status == iced::widget::button::Status::Hovered;
            let (bg, ink) = if on {
                (look.accent_soft, look.accent_ink)
            } else if hovered {
                (look.press, look.p.text)
            } else {
                (look.p.well, look.p.text2)
            };
            iced::widget::button::Style {
                background: Some(Background::Color(bg)),
                text_color: ink,
                border: Border {
                    radius: R_PILL.into(),
                    ..Border::default()
                },
                ..iced::widget::button::Style::default()
            }
        });
    super::tip_on(&look, button, tip)
}

/// A button that opens a list: its current value and a chevron.
pub fn list_button<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    open: bool,
    fill: bool,
    ground: Ground,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let mut words = container(plain(Role::Body, label.into())).clip(true);
    if fill {
        words = words.width(Length::Fill);
    }
    let content = row![
        words,
        super::icon_sized(super::icons::CHEVRON_DOWN, 12.0, look.p.text3)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let width = if fill { Length::Fill } else { Length::Shrink };
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(width)
    .height(Length::Fixed(H_LG))
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: SP3,
        right: 10.0,
    })
    .on_press(on_press)
    .style(move |_, status| {
        let lit = open || status == iced::widget::button::Status::Hovered;
        iced::widget::button::Style {
            background: Some(Background::Color(ground_color(&look, ground))),
            text_color: if lit { look.p.text } else { look.p.text2 },
            border: Border {
                color: if lit { look.line_strong } else { ring(&look) },
                width: 1.0,
                radius: R_PILL.into(),
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}

/// A wrapped block of mono text in `ink`. The face stays mono when the text holds Arabic.
pub fn mono_block<'a, M: 'a>(look: &Look, ink: Ink, content: impl Into<String>) -> Element<'a, M> {
    text(content.into())
        .font(super::fonts::mono())
        .size(AREA_SIZE)
        .line_height(LineHeight::Absolute(AREA_LINE.into()))
        .shaping(iced::widget::text::Shaping::Advanced)
        .color(look.ink(ink))
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}

fn in_rtl_line(content: &str, at: usize) -> bool {
    let from = content[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = content[from..].split('\n').next().unwrap_or_default();
    line.chars()
        .any(|c| ('\u{590}'..='\u{8FF}').contains(&c) || ('\u{FB1D}'..='\u{FEFC}').contains(&c))
}

/// Text in the mono face with the byte ranges in `marks` washed in the accent.
pub fn marked<'a, M: 'a>(look: &Look, content: &str, marks: &[(usize, usize)]) -> Element<'a, M> {
    let wash = alpha(look.accent_ink, 28.0);
    let mut spans: Vec<iced::widget::text::Span<'a, (), Font>> = Vec::new();
    let mut at = 0;
    for &(start, end) in marks {
        let (Some(before), Some(hit)) = (content.get(at..start), content.get(start..end)) else {
            continue;
        };
        if !before.is_empty() {
            spans.push(span(before.to_owned()));
        }
        // The wash lands on the wrong letters in a right-to-left line, so the ink marks it there.
        spans.push(if in_rtl_line(content, start) {
            span(hit.to_owned()).color(look.accent_ink)
        } else {
            span(hit.to_owned()).background(wash).border(Border {
                radius: R_MICRO.into(),
                ..Border::default()
            })
        });
        at = end;
    }
    if let Some(rest) = content.get(at..).filter(|rest| !rest.is_empty()) {
        spans.push(span(rest.to_owned()));
    }
    rich_text(spans)
        .font(super::fonts::mono())
        .size(AREA_SIZE)
        .line_height(LineHeight::Absolute(AREA_LINE.into()))
        .color(look.ink(Ink::Text))
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}
