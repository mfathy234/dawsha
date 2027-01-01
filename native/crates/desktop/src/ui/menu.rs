//! Menus and popups: the New session menu, context menus, "More" menus and toasts.

use super::list::Lead;
use super::look::{Ink, Look};
use super::states::Severity;
use super::tokens::*;
use super::typo::{line, t, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// One menu option that the keyboard is on when `current`.
pub fn menu_row<'a, M: Clone + 'a>(
    look: &Look,
    lead: Lead<'a, M>,
    label: impl Into<String>,
    hint: Option<String>,
    current: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    option(look, lead, label.into(), hint, (false, current), on_press)
}

/// One menu option. `checked` shows a trailing check and the selected fill.
pub fn menu_item<'a, M: Clone + 'a>(
    look: &Look,
    lead: Lead<'a, M>,
    label: impl Into<String>,
    hint: Option<String>,
    checked: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    option(look, lead, label.into(), hint, (checked, false), on_press)
}

/// A menu option that removes something, in the error colour.
pub fn menu_danger<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(
        container(super::fit_line(
            &look,
            Role::Body,
            Ink::Danger,
            label.into(),
        ))
        .height(Length::Fill)
        .align_y(Vertical::Center),
    )
    .menu_row()
    .danger(true)
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, 10.0]))
    .on_press_maybe(on_press)
    .style(move |_, status| item_style(&look, false, status))
    .into()
}

/// The keys of a row, printed on every theme.
fn key_words<'a>(look: &Look, hint: String) -> iced::widget::Text<'a> {
    let hint = crate::shortcuts::shown(&hint);
    if look.sharp() {
        return line(look, Role::MonoSm, Ink::Text3, hint);
    }
    line(look, Role::Caption, Ink::Text3, hint).font(super::fonts::mono())
}

fn option<'a, M: Clone + 'a>(
    look: &Look,
    lead: Lead<'a, M>,
    label: String,
    hint: Option<String>,
    (checked, current): (bool, bool),
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let mut content = row![].spacing(SP2).align_y(Vertical::Center);
    match lead {
        Lead::None => {}
        Lead::Icon(icon) | Lead::Well(icon) => {
            content = content.push(super::icon_sized(icon, ICON_MD, look.p.text2))
        }
        Lead::Element(element) => content = content.push(element),
    }
    let ink = if checked { look.checked() } else { Ink::Text };
    content = content.push(
        container(super::fit_line(&look, Role::Body, ink, label))
            .width(Length::Fill)
            .clip(true),
    );
    if let Some(hint) = hint {
        content = content.push(key_words(&look, hint));
    }
    if checked {
        content = content.push(super::icon_ink(
            &look,
            super::icons::CHECK,
            ICON_SM,
            look.checked(),
        ));
    }
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .menu_row()
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, 10.0]))
    .on_press_maybe(on_press)
    .style(move |_, status| {
        // The row the arrow keys stand on looks hovered.
        let status = if current && status == iced::widget::button::Status::Active {
            iced::widget::button::Status::Hovered
        } else {
            status
        };
        item_style(&look, checked, status)
    })
    .into()
}

/// A menu row that may be checked, marked when the keyboard is on it.
pub fn menu_item_at<'a, M: Clone + 'a>(
    look: &Look,
    lead: Lead<'a, M>,
    label: impl Into<String>,
    state: (bool, bool),
    on_press: Option<M>,
) -> Element<'a, M> {
    option(look, lead, label.into(), None, state, on_press)
}

/// A menu row with a second line saying what it does. A checked row shows a check; a row without a message is dimmed
/// and cannot be pressed.
pub fn menu_entry<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    detail: Option<String>,
    checked: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let off = on_press.is_none();
    let ink = if off { Ink::Text3 } else { Ink::Text };
    let height = if detail.is_some() {
        super::tokens::ROW_TALL
    } else {
        H_LG
    };
    let mut words = column![line(&look, Role::Body, ink, label.into())];
    if let Some(detail) = detail {
        words = words.push(line(&look, Role::Caption, Ink::Text3, detail));
    }
    let mut content = row![container(words).width(Length::Fill).clip(true)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    if checked {
        content = content.push(super::icon_sized(
            super::icons::CHECK,
            ICON_SM,
            look.accent_ink,
        ));
    }
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .menu_row()
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding::from([0.0, 10.0]))
    .on_press_maybe(on_press)
    .style(move |_, status| item_style(&look, false, status))
    .into()
}

/// A menu row of `height` made of `face`; `current` fills it, without turning its words the accent colour.
pub fn menu_face<'a, M: Clone + 'a>(
    look: &Look,
    face: impl Into<Element<'a, M>>,
    height: f32,
    current: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .menu_row()
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding::from([0.0, SP2]))
    .on_press(on_press)
    .style(move |_, status| {
        let mut style = item_style(&look, false, status);
        if current {
            style.background = Some(Background::Color(look.p.pop));
        }
        style
    })
    .into()
}

/// A row of a searched list inside a menu; `lit` is where the keyboard is.
pub fn menu_hit<'a, M: Clone + 'a>(
    look: &Look,
    face: impl Into<Element<'a, M>>,
    height: f32,
    lit: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .menu_row()
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding::from([0.0, SP2]))
    .on_press(on_press)
    .style(move |_, status| {
        let mut style = item_style(&look, false, status);
        if lit {
            style.background = Some(Background::Color(look.press));
        }
        style
    })
    .into()
}

/// A two-line menu option made of `face`, as wide as its menu.
pub fn menu_press<'a, M: Clone + 'a>(
    look: &Look,
    face: impl Into<Element<'a, M>>,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(
        container(face)
            .height(Length::Fill)
            .align_y(iced::Alignment::Center),
    )
    .menu_row()
    .width(Length::Fill)
    .height(Length::Fixed(super::tokens::ROW_TALL))
    .padding(iced::Padding::from([0.0, 10.0]))
    .on_press(on_press)
    .style(move |_, status| item_style(&look, false, status))
    .into()
}

/// A line of a list that is pressed like a menu option; `chosen` keeps it lit.
pub fn press_row<'a, M: Clone + 'a>(
    look: &Look,
    face: impl Into<Element<'a, M>>,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(face)
        .menu_row()
        .width(Length::Fill)
        .padding(super::tokens::SP1)
        .on_press(on_press)
        .style(move |_, status| item_style(&look, chosen, status))
        .into()
}

/// As [`press_row`] in a list that draws the lit row's fill itself, so that the fill can glide
/// ([`super::slide::glide`]).
pub fn press_row_lit<'a, M: Clone + 'a>(
    look: &Look,
    face: impl Into<Element<'a, M>>,
    lit: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(face)
        .menu_row()
        .width(Length::Fill)
        .padding(super::tokens::SP1)
        .on_press(on_press)
        .style(move |_, status| {
            let mut style = item_style(&look, false, status);
            if lit {
                style.background = None;
            }
            style
        })
        .into()
}

/// As [`press_row`], taller and calmer: for a long list where one row is always lit and the list draws its fill.
pub fn press_row_calm<'a, M: Clone + 'a>(
    look: &Look,
    face: impl Into<Element<'a, M>>,
    lit: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(face)
        .menu_row()
        .width(Length::Fill)
        .padding(super::tokens::SP2)
        .on_press(on_press)
        .style(move |_, status| {
            let mut style = item_style(&look, false, status);
            if lit {
                style.background = None;
            }
            style
        })
        .into()
}

/// The style of a menu option.
pub fn item_style(
    look: &Look,
    checked: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let bg = match status {
        _ if checked => look.chosen_colors().0,
        iced::widget::button::Status::Hovered => look.hover,
        iced::widget::button::Status::Pressed => look.press,
        _ => Color::TRANSPARENT,
    };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        text_color: look.p.text,
        border: Border {
            radius: R_TILE.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    }
}

/// A group label inside a menu.
pub fn menu_group<'a, M: 'a>(look: &Look, label: impl Into<String>) -> Element<'a, M> {
    container(line(look, Role::Caption, Ink::Text3, label.into()))
        .padding(Padding {
            top: SP2,
            right: 10.0,
            bottom: SP1,
            left: 10.0,
        })
        .into()
}

/// A rule between menu groups.
pub fn menu_separator<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    container(super::card::rule(look.line))
        .padding(Padding::from([SP1, 0.0]))
        .into()
}

/// A small bar that floats over content.
pub fn float<'a, M: 'a>(look: &Look, content: Element<'a, M>) -> Element<'a, M> {
    let look = *look;
    container(content)
        .padding(SP1)
        .style(move |_| super::card::overlay_style(&look, R_POP))
        .into()
}

/// The menu surface around `items`, `height` tall, scrolling what does not fit.
pub fn menu_scroll<'a, M: 'a>(
    look: &Look,
    (width, height): (f32, f32),
    id: &'static str,
    items: Element<'a, M>,
) -> Element<'a, M> {
    let look = *look;
    container(super::layout::named_scroll(
        &look,
        id,
        container(items).padding(SP1),
    ))
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .style(move |_| super::card::overlay_style(&look, R_POP))
    .into()
}

/// One row of a menu that the keyboard walks: its lead, words, shortcut and state.
pub struct Action<M> {
    pub label: String,
    pub hint: Option<String>,
    pub danger: bool,
    pub checked: bool,
    /// The keyboard stands on it.
    pub current: bool,
    /// Why it cannot be pressed, shown as a tooltip.
    pub reason: Option<&'static str>,
    /// None when it cannot be pressed.
    pub press: Option<M>,
}

pub fn menu_action<'a, M: Clone + 'a>(
    look: &Look,
    lead: Option<Element<'a, M>>,
    action: Action<M>,
) -> Element<'a, M> {
    let look = *look;
    // The current choice cannot be pressed either, yet it is not off.
    let off = action.press.is_none() && !action.checked;
    let ink = match (off, action.danger) {
        (true, _) => Ink::Text3,
        (false, true) => Ink::Danger,
        (false, false) => Ink::Text,
    };
    let mut content = row![].spacing(SP2).align_y(Vertical::Center);
    if let Some(lead) = lead {
        content = content.push(container(lead).center_x(Length::Fixed(ICON_MD)));
    }
    content = content.push(
        container(super::fit_line(&look, Role::Body, ink, action.label))
            .width(Length::Fill)
            .clip(true),
    );
    if let Some(hint) = action.hint {
        content = content.push(key_words(&look, hint));
    }
    if action.checked {
        content = content.push(super::icon_sized(
            super::icons::CHECK,
            ICON_MD,
            look.accent_ink,
        ));
    }
    let (checked, current) = (action.checked, action.current);
    let button = super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, SP2]))
    .menu_row()
    .on_press_maybe(action.press)
    .style(move |_, status| {
        use iced::widget::button::Status;
        let status = match status {
            Status::Active if current => Status::Hovered,
            other => other,
        };
        item_style(&look, checked, status)
    });
    match action.reason {
        Some(reason) => super::tip_on(&look, button, reason.to_string()),
        None => button.into(),
    }
}

/// The menu surface around `items`, `width` wide.
pub fn menu<'a, M: 'a>(look: &Look, width: f32, items: Vec<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(column(items).spacing(SP_H))
        .width(Length::Fixed(width))
        .padding(SP1)
        .style(move |_| super::card::overlay_style(&look, R_POP))
        .into()
}

/// Where a popup hangs from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// Under the top bar, `inset` from the window's start edge.
    TopStart(f32),
    /// Under the top bar, `inset` from the window's end edge.
    TopEnd(f32),
    /// Above the status bar, inset from the window's start edge.
    BottomStart(f32),
    /// Above the status bar, inset from the window's end edge.
    BottomEnd(f32),
    /// With its top start corner at this point of the window.
    At(f32, f32),
}

/// Places `popup` over the window; a click outside it sends `on_close`.
pub fn popup_layer<'a, M: Clone + 'a>(
    popup: Element<'a, M>,
    anchor: Anchor,
    on_close: M,
) -> Element<'a, M> {
    // Opaque, so what lies under an open menu no longer feels the pointer: no tooltip stays up.
    let backdrop = iced::widget::opaque(
        mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(on_close.clone()),
    );
    let (padding, align, vertical) = match anchor {
        Anchor::TopStart(inset) => (
            Padding {
                top: TOP_BAR - SP1,
                left: inset,
                right: 0.0,
                bottom: 0.0,
            },
            Horizontal::Left,
            Vertical::Top,
        ),
        Anchor::TopEnd(inset) => (
            Padding {
                top: TOP_BAR - SP1,
                left: 0.0,
                right: inset,
                bottom: 0.0,
            },
            Horizontal::Right,
            Vertical::Top,
        ),
        Anchor::BottomStart(inset) => (
            Padding {
                top: 0.0,
                left: inset,
                right: 0.0,
                bottom: 27.0 + SP4,
            },
            Horizontal::Left,
            Vertical::Bottom,
        ),
        Anchor::At(x, y) => (
            Padding {
                top: y.max(0.0),
                left: x.max(0.0),
                right: 0.0,
                bottom: 0.0,
            },
            Horizontal::Left,
            Vertical::Top,
        ),
        Anchor::BottomEnd(inset) => (
            Padding {
                top: 0.0,
                left: 0.0,
                right: inset,
                bottom: 27.0 + SP4,
            },
            Horizontal::Right,
            Vertical::Bottom,
        ),
    };
    // From the side of the control: a menu above a foot control comes up, every other one down.
    let rise = match anchor {
        Anchor::BottomStart(_) | Anchor::BottomEnd(_) => super::motion::MENU_RISE,
        _ => -super::motion::MENU_RISE,
    };
    let placed = container(super::enter::enter(
        super::focus::layer_closing(iced::widget::opaque(popup), on_close),
        rise,
        super::motion::MENU,
    ))
    .padding(padding)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(align)
    .align_y(vertical);
    iced::widget::stack![backdrop, placed].into()
}

/// The surface of a toast; its icon alone says how serious it is.
pub fn toast_style(look: &Look) -> container::Style {
    let mut style = super::card::overlay_style(look, R_CARD);
    style.border.color = look.line;
    style
}

/// A toast at the bottom end corner: a message about something the user just did or background work.
pub fn toast<'a, M: Clone + 'a>(
    look: &Look,
    severity: Severity,
    message: impl Into<String>,
    actions: Vec<Element<'a, M>>,
    on_close: M,
) -> Element<'a, M> {
    let card = toast_card(look, severity, message.into(), actions, on_close);
    corner(super::enter::enter(
        card,
        super::motion::ARRIVE_RISE,
        super::motion::ARRIVE,
    ))
}

/// A dismissed toast on its way out, past the window's edge; it takes no press.
pub fn leaving_toast<'a, M: Clone + 'a>(
    look: &Look,
    severity: Severity,
    message: String,
    on_close: M,
    since: std::time::Instant,
) -> Element<'a, M> {
    let card = toast_card(look, severity, message, Vec::new(), on_close);
    corner(super::shift::leave(
        card,
        since,
        super::motion::LEAVE,
        super::shift::Way::Right(SP4),
    ))
}

fn corner<'a, M: 'a>(card: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(card)
        .padding(SP4)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Bottom)
        .into()
}

fn toast_card<'a, M: Clone + 'a>(
    look: &Look,
    severity: Severity,
    message: String,
    actions: Vec<Element<'a, M>>,
    on_close: M,
) -> Element<'a, M> {
    let tone = match severity {
        Severity::Info => look.accent_ink,
        Severity::Warning => look.needs_ink,
        Severity::Error => look.p.err,
    };
    let icon = if severity == Severity::Info {
        super::icons::CIRCLE_CHECK
    } else {
        super::icons::CIRCLE_ALERT
    };
    // Buttons under the words top-align the row, so the icon drops to the first line's centre.
    let drop = if actions.len() > 1 { SP1 / 2.0 } else { 0.0 };
    let mut content = row![
        container(super::icon_sized(icon, ICON_MD, tone)).padding(Padding::ZERO.top(drop)),
        container(t(look, Role::Body, message)).width(Length::Fill)
    ]
    .spacing(10)
    .align_y(Vertical::Center);
    // Two buttons beside the words squeeze them onto several lines, so they go in a row under them.
    let mut under = None;
    if actions.len() > 1 {
        // Their words start where the message does.
        let indent = ICON_MD + 10.0 - SP1 - SP3;
        let mut buttons = row![Space::new().width(indent)].spacing(SP1);
        for action in actions {
            buttons = buttons.push(action);
        }
        under = Some(buttons);
    } else {
        for action in actions {
            content = content.push(action);
        }
    }
    content = content.push(super::button::icon_btn(
        look,
        super::icons::CLOSE,
        "Dismiss",
        super::button::IconSize::Sm,
        false,
        Some(on_close),
    ));
    let content: Element<'a, M> = match under {
        Some(buttons) => column![content.align_y(Vertical::Top), buttons]
            .spacing(SP1)
            .into(),
        None => content.into(),
    };
    let look = *look;
    container(content)
        .max_width(380.0)
        .padding(Padding {
            top: 6.0,
            right: 6.0,
            bottom: 6.0,
            left: 10.0,
        })
        .style(move |_| toast_style(&look))
        .into()
}

/// A popup in the middle of the window, `top` from its top; a click outside it sends `on_close`.
pub fn popup_centered<'a, M: Clone + 'a>(
    popup: Element<'a, M>,
    top: f32,
    on_close: M,
) -> Element<'a, M> {
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(on_close);
    let placed = container(super::enter::enter(
        super::focus::layer(iced::widget::opaque(popup)),
        super::motion::ARRIVE_RISE,
        super::motion::ARRIVE,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top,
        ..Padding::ZERO
    })
    .align_x(Horizontal::Center);
    iced::widget::stack![backdrop, placed].into()
}
