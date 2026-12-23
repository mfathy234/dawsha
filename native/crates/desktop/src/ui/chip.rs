//! Chips: small round labels with a soft fill. Read-only unless given a message.

use super::icons::Icon;
use super::look::{alpha, Ink, Look};
use super::shade::{shade, Tones};
use super::tokens::*;
use super::typo::{line, plain, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// What a chip says about its subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Plain information.
    Neutral,
    /// Quiet information.
    Muted,
    /// Live, ok.
    Accent,
    /// A session at work, in the colour its state has everywhere.
    Working,
    /// Needs the user.
    Needs,
    /// Finished.
    Done,
    /// Failed or exited.
    Error,
    /// Inside an anchor card.
    OnDark,
    /// Needs the user, inside an anchor card.
    NeedsOnDark,
}

/// Chip height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipSize {
    /// 20 px.
    Sm,
    /// 22 px.
    Md,
    /// 28 px.
    Lg,
}

/// Fill and ink of a tone.
pub fn tone_colors(look: &Look, tone: Tone) -> (Color, Color) {
    match tone {
        Tone::Neutral => (look.fill_neutral, look.p.text2),
        Tone::Muted => (look.fill_neutral, look.p.text3),
        Tone::Accent => (look.accent_soft, look.accent_ink),
        Tone::Working => (alpha(look.p.working, 14.0), look.p.working),
        Tone::Needs => (look.needs_soft, look.needs_ink),
        Tone::Done => (look.done_soft, look.p.done),
        Tone::Error => (look.danger_soft, look.p.err),
        Tone::OnDark => (alpha(Color::WHITE, 10.0), look.anchor_ink),
        Tone::NeedsOnDark => (
            Color::from_rgba8(255, 165, 79, 0.22),
            Color::from_rgb8(0xff, 0xc5, 0x8f),
        ),
    }
}

/// The pill behind a chip of `tone`.
pub fn chip_style(look: &Look, tone: Tone) -> container::Style {
    container::Style {
        background: Some(Background::Color(tone_colors(look, tone).0)),
        border: Border {
            radius: R_PILL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A chip. Build with [`chip`], then convert into an element.
pub struct Chip<M> {
    look: Look,
    tone: Tone,
    size: ChipSize,
    label: String,
    icon: Option<Icon>,
    dot: bool,
    dot_color: Option<Color>,
    mono: bool,
    on_press: Option<M>,
    eases: Option<u64>,
}

/// A chip saying `label` in `tone`.
pub fn chip<M>(look: &Look, tone: Tone, label: impl Into<String>) -> Chip<M> {
    Chip {
        look: *look,
        tone,
        size: ChipSize::Md,
        label: label.into(),
        icon: None,
        dot: false,
        dot_color: None,
        mono: false,
        on_press: None,
        eases: None,
    }
}

/// A compact HTTP method label using the method colours from the HTTP workspace.
pub fn method_chip<M>(look: &Look, method: impl Into<String>) -> Chip<M> {
    let method = method.into();
    let tone = match method.to_ascii_uppercase().as_str() {
        "GET" => Tone::Accent,
        "POST" => Tone::Done,
        "PUT" | "PATCH" => Tone::Needs,
        "DELETE" => Tone::Error,
        _ => Tone::Muted,
    };
    chip(look, tone, method)
}

impl<M: Clone> Chip<M> {
    /// Sets the height.
    pub fn size(mut self, size: ChipSize) -> Self {
        self.size = size;
        self
    }
    /// Adds a leading icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Adds a leading state dot (pulse chips only).
    pub fn dot(mut self) -> Self {
        self.dot = true;
        self
    }
    /// Adds a leading dot in a colour of its own, as a chart's legend needs.
    pub fn dot_of(mut self, color: Color) -> Self {
        self.dot = true;
        self.dot_color = Some(color);
        self
    }
    /// Uses the mono font (branches, paths).
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    /// Its tone is the state of `of` (a session), whose change of colour eases. Such a chip is not pressed.
    pub fn eases(mut self, of: u64) -> Self {
        self.eases = Some(of);
        self
    }
    /// Makes the chip clickable.
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
    /// Makes the chip clickable when a message is present.
    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.on_press = message;
        self
    }
}

impl<'a, M: Clone + 'a> From<Chip<M>> for Element<'a, M> {
    fn from(c: Chip<M>) -> Self {
        let look = c.look;
        let tone = c.tone;
        let (fill, ink) = tone_colors(&look, tone);
        let (height, pad, role, icon_size, dot) = match c.size {
            ChipSize::Sm => (H_XS, SP2, Role::Caption, 12.0, 6.0),
            ChipSize::Md => (22.0, 10.0, Role::Secondary, ICON_SM, 7.0),
            ChipSize::Lg => (H_MD, 14.0, Role::Label, ICON_SM, 7.0),
        };
        let role = if c.mono { Role::MonoSm } else { role };
        let mut content = row![].spacing(5).align_y(Vertical::Center);
        if c.dot {
            let dot_ink = c.dot_color.unwrap_or(ink);
            let space = Space::new()
                .width(Length::Fixed(dot))
                .height(Length::Fixed(dot));
            content = content.push(match c.eases {
                Some(of) => {
                    let tones = Tones {
                        ink: dot_ink,
                        fill: dot_ink,
                    };
                    shade(space, of, tones, R_PILL, 0.0)
                }
                None => container(space)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dot_ink)),
                        border: Border {
                            radius: R_PILL.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    })
                    .into(),
            });
        }
        if let Some(icon) = c.icon {
            content = content.push(super::icon_sized(icon, icon_size, ink));
        }
        let label = match c.eases {
            Some(_) => plain(role, c.label),
            None => line(&look, role, Ink::Text, c.label).color(ink),
        };
        let label = if c.size == ChipSize::Md && !c.mono {
            label.font(super::fonts::ui_medium())
        } else {
            label
        };
        content = content.push(label);
        let face = container(content)
            .height(Length::Fixed(height))
            .padding(Padding::from([0.0, pad]))
            .align_y(Vertical::Center);
        if let Some(of) = c.eases {
            return shade(face, of, Tones { ink, fill }, R_PILL, 0.0);
        }
        match c.on_press {
            None => face.style(move |_| chip_style(&look, tone)).into(),
            Some(message) => super::press::press(face)
                .padding(0)
                .on_press(message)
                .style(move |_, status| {
                    let bg = match status {
                        iced::widget::button::Status::Hovered => super::look::mix(ink, fill, 14.0),
                        iced::widget::button::Status::Pressed => super::look::mix(ink, fill, 24.0),
                        _ => fill,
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
                })
                .into(),
        }
    }
}

/// A small count ("3"), 18 px high.
pub fn counter<'a, M: 'a>(look: &Look, tone: Tone, count: impl Into<String>) -> Element<'a, M> {
    let (fill, ink) = tone_colors(look, tone);
    container(line(look, Role::Caption, Ink::Text, count.into()).color(ink))
        .height(Length::Fixed(18.0))
        .center_x(Length::Shrink)
        .padding(Padding::from([0.0, 6.0]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// An agent's letter mark: a small rounded square in the agent's colours.
pub fn mark<'a, M: 'a>(
    look: &Look,
    letter: &'a str,
    bg: Color,
    fg: Color,
    side: f32,
) -> Element<'a, M> {
    container(
        line(look, Role::Caption, Ink::Text, letter)
            .color(fg)
            .font(super::fonts::ui_semi()),
    )
    .width(Length::Fixed(side))
    .height(Length::Fixed(side))
    .center_x(Length::Fixed(side))
    .center_y(Length::Fixed(side))
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            radius: R_BADGE.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// The initials of a name: the first letter of its first and last words.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-'))
        .filter(|word| !word.is_empty())
        .collect();
    let first = words.first().and_then(|word| word.chars().next());
    let last = (words.len() > 1)
        .then(|| words.last().and_then(|word| word.chars().next()))
        .flatten();
    let letters: String = first
        .into_iter()
        .chain(last)
        .flat_map(char::to_uppercase)
        .collect();
    if letters.is_empty() {
        "?".to_string()
    } else {
        letters
    }
}

/// A person's round avatar with their initials; a blank name gives an empty circle.
pub fn avatar<'a, M: 'a>(look: &Look, name: &str) -> Element<'a, M> {
    let letters = if name == " " {
        String::new()
    } else {
        initials(name)
    };
    let fill = look.fill_neutral;
    container(line(look, Role::Caption, Ink::Text2, letters))
        .center_x(Length::Fixed(H_SM))
        .center_y(Length::Fixed(H_SM))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A soft chip in any state colour, for screens not yet moved to [`Tone`].
pub fn tinted<'a, M: 'a>(look: &Look, color: Color, label: impl Into<String>) -> Element<'a, M> {
    let fill = super::look::mix(color, look.p.surface, 14.0);
    container(line(look, Role::Caption, Ink::Text, label.into()).color(color))
        .height(Length::Fixed(H_XS))
        .padding(Padding::from([0.0, SP2]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
