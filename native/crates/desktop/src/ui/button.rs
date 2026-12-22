//! Buttons: every pressable control with a label, plus icon buttons and the split button.

use super::icons::Icon;
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::{container, row, tooltip, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// What a button does, which sets its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A standalone secondary action.
    Default,
    /// The one main action of a region.
    Primary,
    /// A destructive confirmation.
    Danger,
    /// An inline destructive action ("Discard...").
    DangerQuiet,
    /// An action inside a row, card head or toolbar.
    Ghost,
    /// A secondary action on an anchor card.
    OnAnchor,
    /// The one white action on an anchor card.
    Inverse,
}

/// Button height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// 28 px.
    Sm,
    /// 32 px.
    Md,
    /// 36 px.
    Lg,
}

impl Size {
    fn metrics(self) -> (f32, f32) {
        match self {
            Size::Sm => (H_MD, SP3),
            Size::Md => (H_LG, 14.0),
            Size::Lg => (H_XL, 18.0),
        }
    }
}

/// Colours of one button state.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Paint {
    pub bg: Color,
    pub ink: Color,
    pub border: Color,
}

pub(crate) fn paint(look: &Look, kind: Kind, status: iced::widget::button::Status) -> Paint {
    use iced::widget::button::Status::{Disabled, Hovered, Pressed};
    let p = look.p;
    let clear = Color::TRANSPARENT;
    let base = match kind {
        Kind::Default => match status {
            Hovered => Paint {
                bg: mix(p.text, p.raised, 5.0),
                ink: p.text,
                border: look.line,
            },
            Pressed => Paint {
                bg: mix(p.text, p.raised, 12.0),
                ink: p.text,
                border: look.line,
            },
            _ => Paint {
                bg: p.raised,
                ink: p.text,
                border: look.line_strong,
            },
        },
        Kind::Primary => Paint {
            bg: match status {
                Hovered => mix(p.accent, Color::WHITE, 92.0),
                Pressed => look.accent_press,
                _ => p.accent,
            },
            ink: p.on_accent,
            border: clear,
        },
        Kind::Danger => Paint {
            bg: match status {
                Hovered => mix(look.danger_fill, Color::WHITE, 92.0),
                Pressed => mix(look.danger_fill, Color::BLACK, 90.0),
                _ => look.danger_fill,
            },
            ink: look.on_danger_fill,
            border: clear,
        },
        Kind::DangerQuiet => Paint {
            bg: match status {
                Hovered => look.hover,
                Pressed => look.press,
                _ => clear,
            },
            ink: p.err,
            border: clear,
        },
        Kind::Ghost => match status {
            Hovered => Paint {
                bg: look.hover,
                ink: p.text,
                border: clear,
            },
            Pressed => Paint {
                bg: look.press,
                ink: p.text,
                border: clear,
            },
            _ => Paint {
                bg: clear,
                ink: p.text2,
                border: clear,
            },
        },
        Kind::OnAnchor => Paint {
            bg: alpha(
                Color::WHITE,
                match status {
                    Hovered => 12.0,
                    Pressed => 16.0,
                    _ => 8.0,
                },
            ),
            ink: look.anchor_ink,
            border: alpha(Color::WHITE, 14.0),
        },
        Kind::Inverse => Paint {
            bg: match status {
                Hovered => Color::from_rgb8(0xe9, 0xec, 0xf1),
                Pressed => Color::from_rgb8(0xdf, 0xe3, 0xea),
                _ => Color::WHITE,
            },
            ink: Color::from_rgb8(0x1d, 0x1a, 0x17),
            border: clear,
        },
    };
    if status == Disabled {
        Paint {
            bg: alpha(base.bg, 55.0),
            ink: alpha(base.ink, 55.0),
            border: alpha(base.border, 55.0),
        }
    } else {
        base
    }
}

pub(crate) fn style(paint: Paint, radius: Radius) -> iced::widget::button::Style {
    iced::widget::button::Style {
        background: Some(Background::Color(paint.bg)),
        text_color: paint.ink,
        border: Border {
            color: paint.border,
            width: if paint.border.a > 0.0 { 1.0 } else { 0.0 },
            radius,
        },
        ..iced::widget::button::Style::default()
    }
}

/// The corner of a button: a pill, or a small round for a quiet destructive link.
fn corner(kind: Kind) -> f32 {
    if kind == Kind::DangerQuiet {
        R_CONTROL
    } else {
        R_PILL
    }
}

/// The style a labelled button of `kind` draws in `status`.
pub fn button_style(
    look: &Look,
    kind: Kind,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    style(paint(look, kind, status), corner(kind).into())
}

/// The style a round icon button draws in `status`; `on` marks a pressed-in toggle.
pub fn icon_style(
    look: &Look,
    on: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut paint = paint(look, Kind::Ghost, status);
    if on {
        paint.bg = look.accent_soft;
        paint.ink = look.accent_ink;
    }
    style(paint, R_PILL.into())
}

/// A labelled button. Build with [`btn`], add parts, then convert into an element.
pub struct Btn<'a, M> {
    look: Look,
    kind: Kind,
    size: Size,
    label: String,
    icon: Option<Icon>,
    trailing: Option<Icon>,
    hint: Option<String>,
    on_press: Option<M>,
    fill: bool,
    font: Option<iced::Font>,
    _life: std::marker::PhantomData<&'a ()>,
}

/// A button labelled with a verb and its object ("Add project").
pub fn btn<'a, M>(look: &Look, kind: Kind, label: impl Into<String>) -> Btn<'a, M> {
    Btn {
        look: *look,
        kind,
        size: Size::Md,
        label: label.into(),
        icon: None,
        trailing: None,
        hint: None,
        on_press: None,
        fill: false,
        font: None,
        _life: std::marker::PhantomData,
    }
}

impl<'a, M: Clone + 'a> Btn<'a, M> {
    /// Sets the height.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
    /// Adds a leading icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Adds a trailing icon, such as the arrow of a button that opens a menu.
    pub fn trailing(mut self, icon: Icon) -> Self {
        self.trailing = Some(icon);
        self
    }
    /// Adds a trailing keyboard hint ("Ctrl K").
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    /// What the button does; without one it shows disabled.
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
    /// Like [`Btn::on_press`], disabled when `None`.
    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.on_press = message;
        self
    }
    /// Stretches the button to its row's width.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
    /// Uses a chosen typeface for the button label.
    pub fn font(mut self, font: iced::Font) -> Self {
        self.font = Some(font);
        self
    }
}

impl<'a, M: Clone + 'a> From<Btn<'a, M>> for Element<'a, M> {
    fn from(b: Btn<'a, M>) -> Self {
        let look = b.look;
        let kind = b.kind;
        let (height, pad) = if kind == Kind::DangerQuiet {
            (H_MD, SP2)
        } else {
            b.size.metrics()
        };
        let ink_at_rest = paint(&look, kind, iced::widget::button::Status::Active).ink;
        let icon_size = if b.size == Size::Sm { ICON_SM } else { ICON_MD };
        let mut content = row![].spacing(SP2).align_y(Vertical::Center);
        if let Some(icon) = b.icon {
            content = content.push(super::icon_sized(icon, icon_size, ink_at_rest));
        }
        content = content.push(
            super::typo::plain(Role::Label, b.label)
                .font(b.font.unwrap_or_else(|| Role::Label.metrics().2)),
        );
        if let Some(icon) = b.trailing {
            content = content.push(super::icon_sized(icon, ICON_SM, ink_at_rest));
        }
        if let Some(hint) = b.hint {
            content = content.push(key_hint(&look, hint, ink_at_rest));
        }
        let width = if b.fill { Length::Fill } else { Length::Shrink };
        let face = container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center);
        let face = if b.fill {
            face.center_x(Length::Fill)
        } else {
            face
        };
        super::press::press(face)
            .height(Length::Fixed(height))
            .width(width)
            .padding(Padding::from([0.0, pad]))
            .on_press_maybe(b.on_press)
            .style(move |_, status| button_style(&look, kind, status))
            .into()
    }
}

/// A keyboard hint pill, tinted by the ink of the control it sits in.
pub fn key_hint<'a, M: 'a>(look: &Look, hint: impl Into<String>, ink: Color) -> Element<'a, M> {
    container(line(look, Role::Caption, Ink::Text, hint.into()).color(ink))
        .height(Length::Fixed(H_XS))
        .padding(Padding::from([0.0, 7.0]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(alpha(ink, 16.0))),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// Icon button size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconSize {
    /// 24 px.
    Sm,
    /// 28 px.
    Md,
    /// 32 px, with an 18 px icon: the top bar.
    Lg,
}

/// A round icon button. Every icon button carries a tooltip naming what it does.
pub fn icon_btn<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    tip: &'a str,
    size: IconSize,
    on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let (side, glyph) = match size {
        IconSize::Sm => (H_SM, ICON_SM),
        IconSize::Md => (H_MD, ICON_MD),
        IconSize::Lg => (H_LG, ICON_LG),
    };
    let ink = if on { look.accent_ink } else { look.p.text2 };
    let face = container(super::icon_sized(icon, glyph, ink))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| icon_style(&look, on, status));
    tip_on(&look, button, tip)
}

/// Shows `label` as a tooltip under `content`.
pub fn tip_on<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    label: impl Into<String>,
) -> Element<'a, M> {
    let look = *look;
    let bubble = container(line(&look, Role::Secondary, Ink::Text, label.into()))
        .padding(Padding::from([6.0, 8.0]))
        .style(move |_| super::card::overlay_style(&look, 8.0));
    tooltip(content, bubble, tooltip::Position::Bottom)
        .gap(6)
        .padding(0)
        .delay(std::time::Duration::from_millis(500))
        .into()
}

/// A split button: the main action and a chevron that opens its menu.
pub fn split<'a, M: Clone + 'a>(
    look: &Look,
    kind: Kind,
    size: Size,
    label: impl Into<String>,
    hint: Option<String>,
    on_main: M,
    on_menu: M,
) -> Element<'a, M> {
    let look = *look;
    let (height, pad) = size.metrics();
    let ink = paint(&look, kind, iced::widget::button::Status::Active).ink;
    let mut main = row![super::icon_sized(super::icons::PLUS, ICON_SM, ink)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    main = main.push(line(&look, Role::Label, Ink::Text, label.into()).color(ink));
    if let Some(hint) = hint {
        main = main.push(key_hint(&look, hint, ink));
    }
    let start = Radius {
        top_left: R_PILL,
        bottom_left: R_PILL,
        top_right: 0.0,
        bottom_right: 0.0,
    };
    let end = Radius {
        top_left: 0.0,
        bottom_left: 0.0,
        top_right: R_PILL,
        bottom_right: R_PILL,
    };
    let main = super::press::press(
        container(main)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(height))
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: pad,
        right: SP3,
    })
    .on_press(on_main)
    .style(move |_, status| style(over_pill(&look, kind, status), start));
    let chevron = super::press::press(
        container(super::icon_sized(super::icons::CHEVRON_DOWN, ICON_SM, ink))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(30.0))
    .height(Length::Fixed(height))
    .padding(0)
    .on_press(on_menu)
    .style(move |_, status| style(over_pill(&look, kind, status), end));
    let rest = paint(&look, kind, iced::widget::button::Status::Active).bg;
    let divider = container(
        container(Space::new().width(Length::Fixed(1.0)).height(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(alpha(ink, 20.0))),
                ..container::Style::default()
            }
        }),
    )
    .height(Length::Fixed(height))
    .padding(Padding::from([SP2, 0.0]))
    .style(move |_| container::Style {
        background: Some(Background::Color(rest)),
        ..container::Style::default()
    });
    // One pill behind both halves, so a seam between them shows the button's colour, never the bar.
    container(row![main, divider, chevron])
        .style(move |_| container::Style {
            background: Some(Background::Color(rest)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A split half: clear at rest (the shared pill shows), its own hover and press colours otherwise.
fn over_pill(look: &Look, kind: Kind, status: iced::widget::button::Status) -> Paint {
    let mut painted = borderless(paint(look, kind, status));
    if kind == Kind::Primary && status == iced::widget::button::Status::Hovered {
        painted.bg = look.accent_hover;
    }
    if status == iced::widget::button::Status::Active {
        Paint {
            bg: Color::TRANSPARENT,
            ..painted
        }
    } else {
        painted
    }
}

fn borderless(paint: Paint) -> Paint {
    Paint {
        border: Color::TRANSPARENT,
        ..paint
    }
}
