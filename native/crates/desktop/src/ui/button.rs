//! Buttons: every pressable control with a label, plus icon buttons and the split button.

use super::icons::Icon;
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use crate::shortcuts::shown;
use iced::alignment::{Horizontal, Vertical};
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
    /// 24 px.
    Xs,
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
            Size::Xs => (H_SM, SP2),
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
        // On Notebook the pen line carries it.
        Kind::Default if look.paper() => Paint {
            bg: match status {
                Hovered => mix(p.text, p.surface, 6.0),
                Pressed => mix(p.text, p.surface, 12.0),
                _ => p.surface,
            },
            ink: p.text,
            border: look.edge().0,
        },
        // On a light theme the fill alone carries the button: an edge there reads as a box.
        Kind::Default if look.light => Paint {
            bg: mix(
                p.text,
                p.surface,
                match status {
                    Hovered => 12.0,
                    Pressed => 18.0,
                    _ => 8.0,
                },
            ),
            ink: p.text,
            border: clear,
        },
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
    let radius = match kind {
        Kind::Primary | Kind::Danger => look.block(R_PILL),
        _ => look.corners(corner(kind)),
    };
    let mut style = style(paint(look, kind, status), radius);
    if look.paper() && style.border.width > 0.0 {
        style.border.width = if look.sharp() {
            look.edge().1
        } else {
            super::paper::PEN
        };
    }
    style
}

/// The style a round icon button draws in `status`; `on` marks a pressed-in toggle.
pub fn icon_style(
    look: &Look,
    on: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let paint = paint(look, Kind::Ghost, status);
    let mut style = style(paint, R_PILL.into());
    if on {
        let (fill, ink) = look.open_colors((look.accent_soft, look.accent_ink));
        opened(look, &mut style, (fill, ink));
    }
    style
}

/// Fills a button that is switched on.
fn opened(look: &Look, style: &mut iced::widget::button::Style, (fill, ink): (Color, Color)) {
    style.background = Some(Background::Color(fill));
    style.text_color = ink;
    let edge = look.open_edge();
    if edge.a > 0.0 {
        style.border.color = edge;
        style.border.width = super::paper::line_width();
    }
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
    pressed: bool,
    fill_start: bool,
    consent: Option<u64>,
    font: Option<iced::Font>,
    role: Role,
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
        pressed: false,
        fill_start: false,
        consent: None,
        font: None,
        role: Role::Action,
        _life: std::marker::PhantomData,
    }
}

/// A button with designed content instead of a text label.
pub fn content_button<'a, M: Clone + 'a>(
    look: &Look,
    kind: Kind,
    content: impl Into<iced::Element<'a, M>>,
    on_press: M,
) -> iced::Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .hug()
        .on_press(on_press)
        .padding(0)
        .style(move |_, status| style(paint(&look, kind, status), 6.0.into()))
        .into()
}

/// A button as wide as its place, for words that need more than one line.
pub fn wide_button<'a, M: Clone + 'a>(
    look: &Look,
    kind: Kind,
    content: impl Into<iced::Element<'a, M>>,
    on_press: M,
) -> iced::Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .on_press(on_press)
        .padding(0)
        .width(Length::Fill)
        .style(move |_, status| style(paint(&look, kind, status), 14.0.into()))
        .into()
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
        self.hint = Some(shown(&hint.into()));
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
    /// Shows a switched-on state (soft accent fill), for a button that toggles an option.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }
    /// Stretches from the start edge and leaves the keyboard hint at the end.
    pub fn fill_start(mut self) -> Self {
        self.fill = true;
        self.fill_start = true;
        self
    }
    /// Answers the question named by `request`: the keyboard never carries over to another one.
    pub fn consent(mut self, request: impl std::hash::Hash) -> Self {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        request.hash(&mut hasher);
        self.consent = Some(hasher.finish());
        self
    }
    /// Writes the label like the page names it stands among.
    pub fn among_names(mut self) -> Self {
        if !self.look.sharp() {
            self.role = Role::Head;
        }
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
        let pressed = b.pressed;
        let ink_at_rest = if pressed {
            look.open_colors((look.accent_soft, look.accent_ink)).1
        } else {
            paint(&look, kind, iced::widget::button::Status::Active).ink
        };
        let icon_size = if matches!(b.size, Size::Xs | Size::Sm) {
            ICON_SM
        } else {
            ICON_MD
        };
        let label = b.label.clone();
        let mut content = row![].spacing(SP2).align_y(Vertical::Center);
        if let Some(icon) = b.icon {
            content = content.push(super::icon_sized(icon, icon_size, ink_at_rest));
        }
        let words = super::typo::plain(b.role, b.label);
        content = content.push(match b.font {
            Some(font) => words.font(font),
            None => words,
        });
        if b.fill_start && b.hint.is_some() {
            content = content.push(Space::new().width(Length::Fill));
        }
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
        let face = if b.fill && !b.fill_start {
            face.center_x(Length::Fill)
        } else {
            face
        };
        // Neither a destructive button nor one that grants something is where the keyboard starts.
        let guarded = matches!(kind, Kind::Danger | Kind::DangerQuiet)
            || label.starts_with("Allow")
            || label.starts_with("Always");
        let mut press = super::press::press(face).key(label).danger(guarded);
        if let Some(request) = b.consent {
            press = press.consent().key(request);
        }
        press
            .height(Length::Fixed(height))
            .width(width)
            .padding(Padding::from([0.0, pad]))
            .on_press_maybe(b.on_press)
            .style(move |_, status| {
                if !pressed {
                    return button_style(&look, kind, status);
                }
                let mut style = button_style(&look, Kind::Ghost, status);
                style.border.radius = corner(kind).into();
                let colors = look.open_colors((look.accent_soft, look.accent_ink));
                opened(&look, &mut style, colors);
                style
            })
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
    /// 36 px, with a 16 px icon: the Files activity rail.
    Rail,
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
    icon_btn_tipped(look, icon, tip, size, (on, true), on_press)
}

/// An [`icon_btn`] that opens a menu: while the menu is `open` it shows no tooltip, which would lie over the menu.
pub fn icon_btn_menu<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    tip: &'a str,
    size: IconSize,
    open: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    icon_btn_tipped(look, icon, tip, size, (open, !open), on_press)
}

fn icon_btn_tipped<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    tip: &'a str,
    size: IconSize,
    (on, tipped): (bool, bool),
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let (side, glyph) = match size {
        IconSize::Sm => (H_SM, ICON_SM),
        IconSize::Md => (H_MD, ICON_MD),
        IconSize::Lg => (H_LG, ICON_LG),
        IconSize::Rail => (36.0, ICON_MD),
    };
    let ink = if on {
        look.open_colors((look.accent_soft, look.accent_ink)).1
    } else {
        look.p.text2
    };
    let face = container(super::icon_sized(icon, glyph, ink))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .key(tip)
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| icon_style(&look, on, status));
    if tipped {
        tip_on(&look, button, shown(tip))
    } else {
        button.into()
    }
}

/// An [`icon_btn`] whose open state is a neutral chip, for a bar where the accent marks something else.
pub fn icon_toggle<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    tip: &'a str,
    on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let colors = look.open_colors((look.tab_fill, look.p.text));
    let ink = if on { colors.1 } else { look.p.text2 };
    let face = container(super::icon_sized(icon, ICON_MD, ink))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .key(tip)
        .width(Length::Fixed(H_MD))
        .height(Length::Fixed(H_MD))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| {
            let mut style = style(paint(&look, Kind::Ghost, status), R_CONTROL.into());
            if on {
                opened(&look, &mut style, colors);
            }
            style
        });
    tip_on(&look, button, shown(tip))
}

/// A small [`icon_btn`] whose tooltip opens above it, for a bar with a native web page right under it.
pub fn icon_btn_above<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    tip: impl Into<String>,
    on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let ink = match (&on_press, on) {
        (None, _) => look.p.text3,
        (Some(_), true) => look.open_colors((look.accent_soft, look.accent_ink)).1,
        (Some(_), false) => look.p.text2,
    };
    let face = container(super::icon_sized(icon, ICON_SM, ink))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .width(Length::Fixed(H_SM))
        .height(Length::Fixed(H_SM))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| icon_style(&look, on, status));
    tip_placed(&look, button, tip, tooltip::Position::Top)
}

/// The least width and the height of the bell's count.
const BADGE: f32 = 14.0;

/// An icon button with its unread count on its corner, "9+" above nine; `tip` says the count in full.
pub fn icon_btn_unread<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    tip: impl Into<String>,
    size: IconSize,
    on: bool,
    on_press: Option<M>,
    count: usize,
) -> Element<'a, M> {
    let button = icon_btn_tipped(look, icon, "", size, (on, false), on_press);
    let button = tip_on(look, button, tip);
    if count == 0 {
        return button;
    }
    let count = if count > 9 {
        "9+".to_string()
    } else {
        count.to_string()
    };
    let fill = look.p.needs;
    let ink = if look.light {
        Color::WHITE
    } else {
        Color::from_rgb8(0x1b, 0x0d, 0x06)
    };
    // Two digits and the plus need a little more than the round badge.
    let width = if count.len() > 1 { 18.0 } else { BADGE };
    let badge = container(
        iced::widget::text(count)
            .size(9)
            .line_height(iced::Pixels(BADGE))
            .font(super::fonts::ui_semi())
            .color(ink),
    )
    .center_x(Length::Fixed(width))
    .height(Length::Fixed(BADGE))
    .style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: R_PILL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    super::badge::badged(button, badge)
}

/// An icon button with a small count badge in its top right corner.
pub fn icon_btn_badged<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    label: &'static str,
    size: IconSize,
    selected: bool,
    message: Option<M>,
    count: usize,
) -> Element<'a, M> {
    // On a small button the number would cover the icon, so a dot stands for it.
    let small = matches!(size, IconSize::Sm | IconSize::Md);
    let button = icon_btn(look, icon, label, size, selected, message);
    if count == 0 {
        return button;
    }
    if small {
        let dot = container(super::inventory::status_dot(look, Ink::Needs, false))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Top)
            .padding(Padding::from(4.0));
        return iced::widget::stack![button, dot].into();
    }
    let count = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };
    let badge = container(super::chip::counter::<M>(
        look,
        super::chip::Tone::Needs,
        count,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Horizontal::Right)
    .align_y(Vertical::Top)
    .padding(Padding::from([0.0, 2.0]));
    iced::widget::stack![button, badge].into()
}

/// A list entry of two lines, each ending in "…" when it does not fit; `selected` raises it.
pub fn block_row<'a, M: Clone + 'a>(
    look: &Look,
    title: impl Into<String>,
    detail: impl Into<String>,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let words = iced::widget::column![
        super::list::fit_line(&look, Role::Label, Ink::Text, title.into()),
        super::list::fit_line(&look, Role::Caption, Ink::Text3, detail.into()),
    ]
    .spacing(1);
    super::press::press(container(words).width(Length::Fill))
        .row()
        .width(Length::Fill)
        .padding(Padding::from([SP1, SP2]))
        .on_press(on_press)
        .style(move |_, status| {
            let mut painted = paint(&look, Kind::Ghost, status);
            if selected {
                painted.bg = look.p.raised;
            }
            style(painted, R_CONTROL.into())
        })
        .into()
}

/// A full-width drop-down trigger: the choice on one line and, when there is any, its detail under it.
pub fn detail_select<'a, M: Clone + 'a>(
    look: &Look,
    title: impl Into<String>,
    detail: Option<String>,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let title = title.into();
    let words = match detail {
        Some(detail) => iced::widget::column![
            super::list::fit_line(&look, Role::Body, Ink::Text, title),
            super::list::fit_line(&look, Role::Caption, Ink::Text3, detail),
        ],
        None => iced::widget::column![super::typo::tc(&look, Role::Body, Ink::Text, title)],
    }
    .width(Length::Fill)
    .spacing(1);
    let face = row![
        words,
        super::icon_sized(
            if open {
                super::icons::CHEVRON_UP
            } else {
                super::icons::CHEVRON_DOWN
            },
            ICON_SM,
            look.p.text2,
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    super::press::press(container(face).width(Length::Fill))
        .width(Length::Fill)
        .padding(Padding::from([7.0, SP3]))
        .on_press(on_press)
        .style(move |_, status| super::select::trigger_style(&look, status))
        .into()
}

/// Shows `label` as a tooltip under `content`.
pub fn tip_on<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    label: impl Into<String>,
) -> Element<'a, M> {
    tip_placed(look, content, label, tooltip::Position::Bottom)
}

/// [`tip_on`] at the end side, for a row in a list: under it, the words would cover the next row.
pub fn tip_beside<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    label: impl Into<String>,
) -> Element<'a, M> {
    tip_placed(look, content, label, tooltip::Position::Right)
}

fn tip_placed<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    label: impl Into<String>,
    position: tooltip::Position,
) -> Element<'a, M> {
    let look = *look;
    let bubble = container(line(&look, Role::Secondary, Ink::Text, label.into()))
        .padding(Padding::from([6.0, 8.0]))
        .style(move |_| super::card::overlay_style(&look, 8.0));
    tooltip(content, bubble, position)
        .gap(6)
        .padding(0)
        .delay(std::time::Duration::from_millis(500))
        .into()
}

/// A split button's insides: before the icon, between icon and words, before the hairline and
/// the chevron's end cap.
const SPLIT_START: f32 = 11.0;
const SPLIT_GAP: f32 = 7.0;
const SPLIT_END: f32 = 5.0;
const SPLIT_CHEVRON: f32 = 28.0;

/// A split button: the main action and, behind a hairline in the same pill, a chevron that opens
/// its menu. `open` keeps the chevron's end lit while the menu shows.
#[allow(clippy::too_many_arguments)]
pub fn split<'a, M: Clone + 'a>(
    look: &Look,
    kind: Kind,
    size: Size,
    label: impl Into<String>,
    hint: Option<String>,
    open: bool,
    on_main: M,
    on_menu: M,
) -> Element<'a, M> {
    split_with_icon(
        look,
        kind,
        size,
        super::icons::PLUS,
        label,
        hint,
        open,
        on_main,
        on_menu,
    )
}

/// A split button with a caller-selected leading icon.
#[allow(clippy::too_many_arguments)]
pub fn split_with_icon<'a, M: Clone + 'a>(
    look: &Look,
    kind: Kind,
    size: Size,
    icon: Icon,
    label: impl Into<String>,
    hint: Option<String>,
    open: bool,
    on_main: M,
    on_menu: M,
) -> Element<'a, M> {
    let look = *look;
    let (height, _) = size.metrics();
    let ink = paint(&look, kind, iced::widget::button::Status::Active).ink;
    let mut main = row![super::icon_sized(icon, ICON_SM, ink)]
        .spacing(SPLIT_GAP)
        .align_y(Vertical::Center);
    let label = label.into();
    if !label.is_empty() {
        main = main.push(line(&look, Role::Action, Ink::Text, label).color(ink));
    }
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
        left: SPLIT_START,
        right: SPLIT_END,
    })
    .on_press(on_main)
    .style(move |_, status| style(over_pill(&look, kind, status), start));
    let chevron = super::press::press(
        container(super::icon_sized(super::icons::CHEVRON_DOWN, ICON_SM, ink))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(SPLIT_CHEVRON))
    .height(Length::Fixed(height))
    .padding(0)
    .on_press(on_menu)
    .style(move |_, status| {
        let mut painted = over_pill(&look, kind, status);
        if open || status != iced::widget::button::Status::Active {
            painted.bg = alpha(Color::WHITE, 16.0);
        }
        style(painted, end)
    });
    let rest = paint(&look, kind, iced::widget::button::Status::Active).bg;
    let divider = container(
        container(Space::new().width(Length::Fixed(1.0)).height(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(alpha(ink, 22.0))),
                ..container::Style::default()
            }
        }),
    )
    .height(Length::Fixed(height))
    .style(move |_| container::Style {
        background: (!look.sharp()).then_some(Background::Color(rest)),
        ..container::Style::default()
    });
    // One pill behind both halves, so a seam between them shows the button's colour, never the bar.
    container(row![main, divider, chevron])
        .style(move |_| container::Style {
            background: Some(Background::Color(rest)),
            border: Border {
                radius: look.block(R_PILL),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A bordered run configuration picker with a gear, label and dropdown chevron.
pub fn run_config_picker<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    expanded: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = row![
        super::icon_sized(super::icons::SETTINGS, ICON_SM, look.p.text2),
        container(super::typo::plain(
            Role::Label,
            super::fit_width(&label.into(), 134.0, Role::Label, None),
        ))
        .width(Length::Fill)
        .clip(true),
        super::icon_sized(
            if expanded {
                super::icons::CHEVRON_UP
            } else {
                super::icons::CHEVRON_DOWN
            },
            ICON_SM,
            look.p.text2,
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let button = super::press::press(
        container(face)
            .height(Length::Fill)
            .width(Length::Fixed(204.0))
            .padding(Padding::from([0.0, SP3]))
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(H_LG))
    .padding(0)
    .on_press(on_press)
    .style(move |_, status| style(paint(&look, Kind::Default, status), R_CONTROL.into()));
    tip_on(&look, button, "Choose a run configuration")
}

/// A button of the Files run bar: an icon and a word on a control corner, with no border. `go` fills it
/// with the accent; without a message it is greyed out.
pub fn run_button<'a, M: Clone + 'a>(
    look: &Look,
    go: bool,
    icon: Icon,
    label: &'static str,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let (bg, ink) = if go {
        (look.p.accent, look.ink(Ink::OnAccent))
    } else {
        (look.hover, look.p.text)
    };
    let fade = if on_press.is_some() { 100.0 } else { 45.0 };
    let face = row![
        super::icon_sized(icon, ICON_SM, alpha(ink, fade)),
        super::typo::plain(Role::Label, label),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    super::press::press(
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, SP3]))
    .on_press_maybe(on_press)
    .style(move |_, status| {
        let bg = match status {
            iced::widget::button::Status::Hovered if !go => look.press,
            iced::widget::button::Status::Disabled => alpha(bg, 45.0),
            _ => bg,
        };
        iced::widget::button::Style {
            background: Some(Background::Color(bg)),
            text_color: alpha(ink, fade),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        }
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
