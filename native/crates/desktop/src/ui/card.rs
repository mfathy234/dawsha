//! Cards, tiles and the surfaces under overlays: the three elevation levels.

use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::gradient::Linear;
use iced::widget::{column, container, row, Space};
use iced::{
    Background, Border, Color, Degrees, Element, Gradient, Length, Padding, Shadow, Vector,
};

fn shadow(color: Color, y: f32, blur: f32) -> Shadow {
    Shadow {
        color,
        offset: Vector::new(0.0, y),
        blur_radius: blur,
    }
}

/// Level 1: cards, panes and panels.
pub fn card_style(look: &Look) -> container::Style {
    container::Style {
        background: Some(Background::Color(look.card_fill())),
        border: look.card_edge(R_CARD),
        shadow: card_shadow(look),
        ..container::Style::default()
    }
}

/// Under a card: a soft shadow. A flat Lantern card has none.
fn card_shadow(look: &Look) -> Shadow {
    match look.glass {
        _ if look.paper() => look.pinned(),
        // A shadow is drawn at half its strength, so these are twice the drawn ones.
        Some(_) if look.light => shadow(alpha(look.shadow, 20.0), 8.0, 24.0),
        Some(_) => shadow(alpha(look.shadow, 56.0), 8.0, 24.0),
        None if look.p.lantern.is_some() => Shadow::default(),
        None if look.light => shadow(alpha(look.shadow, 10.0), 4.0, 16.0),
        None => shadow(alpha(look.shadow, 30.0), 1.0, 3.0),
    }
}

/// [`card_style`], or nothing when the card sits inside another one.
fn own_card_style(look: &Look) -> container::Style {
    if super::surface::in_card() {
        container::Style::default()
    } else {
        card_style(look)
    }
}

/// The line round a menu or a dialog.
pub(super) fn floating_edge(look: &Look, radius: f32) -> Border {
    if look.paper() {
        return look.outlined(radius);
    }
    Border {
        color: look.line_strong,
        width: 1.0,
        radius: radius.into(),
    }
}

/// Level 2: menus, popups, toasts and tooltips.
pub fn overlay_style(look: &Look, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(look.p.pop)),
        text_color: Some(look.p.text),
        border: floating_edge(look, radius),
        shadow: if look.light {
            shadow(alpha(look.shadow, 22.0), 14.0, 36.0)
        } else {
            shadow(alpha(Color::BLACK, 50.0), 16.0, 40.0)
        },
        ..container::Style::default()
    }
}

/// Level 3: dialogs and the command palette.
pub fn dialog_style(look: &Look) -> container::Style {
    container::Style {
        background: Some(Background::Color(look.p.pop)),
        text_color: Some(look.p.text),
        border: floating_edge(look, R_POP),
        shadow: if look.light {
            shadow(alpha(look.shadow, 28.0), 24.0, 64.0)
        } else {
            shadow(alpha(Color::BLACK, 60.0), 24.0, 64.0)
        },
        ..container::Style::default()
    }
}

/// The dark feature card's surface: a diagonal accent glow, dark in every theme.
pub fn anchor_style(look: &Look) -> container::Style {
    let gradient = Linear::new(Degrees(135.0))
        .add_stop(0.0, look.anchor_from)
        .add_stop(0.58, look.anchor_to)
        .add_stop(1.0, look.anchor_to);
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(gradient))),
        text_color: Some(look.anchor_ink),
        border: Border {
            radius: R_CARD.into(),
            ..Border::default()
        },
        shadow: card_style(look).shadow,
        ..container::Style::default()
    }
}

/// A plain card around `content`, padded 16.
pub fn card<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let look = *look;
    container(super::surface::card_body(content))
        .padding(SP4)
        .style(move |_| own_card_style(&look))
}

/// `soft` as it looks laid over `under`.
fn over(soft: Color, under: Color) -> Color {
    let a = soft.a + under.a * (1.0 - soft.a);
    let mixed = |top: f32, low: f32| (top * soft.a + low * under.a * (1.0 - soft.a)) / a.max(0.001);
    Color {
        r: mixed(soft.r, under.r),
        g: mixed(soft.g, under.g),
        b: mixed(soft.b, under.b),
        a,
    }
}

/// A card in one soft colour that says how something stands, or in none, with no line around it. On a light look the
/// colour lies on the card's own white, as it turns muddy on the ambient light.
pub fn toned<'a, M: 'a>(
    look: &Look,
    tone: Option<Color>,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let fill = match tone {
        Some(tone) if look.light => over(tone, look.card_fill()),
        Some(tone) => tone,
        None if look.light => look.card_fill(),
        None => look.fill_neutral,
    };
    container(content)
        .padding(SP4)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_CARD.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

/// A [`card`] that stands on another card, so it is filled one step lighter.
pub fn card_raised<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let look = *look;
    // On the light glass a raised card is the whiter one; on the dark glass it takes the wash.
    let fill = match look.glass {
        Some(glass) if look.light => glass.card,
        Some(glass) => glass.raised,
        None => look.p.raised,
    };
    card(&look, content).style(move |_| container::Style {
        background: Some(fill.into()),
        ..card_style(&look)
    })
}

/// A card with a head: its title, then trailing chips or ghost tools.
pub fn card_headed<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    trailing: Vec<Element<'a, M>>,
    body: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    headed(look, title, trailing, body, SP4)
}

/// [`card_headed`] for rows that bring their own side padding, so they line up with the title.
pub fn card_rows<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    trailing: Vec<Element<'a, M>>,
    body: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    headed(look, title, trailing, body, 0.0)
}

fn headed<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    trailing: Vec<Element<'a, M>>,
    body: impl Into<Element<'a, M>>,
    side: f32,
) -> container::Container<'a, M> {
    let look = *look;
    let mut head = row![
        line(&look, Role::Name, Ink::Text, title.into()),
        Space::new().width(Length::Fill)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    for item in trailing {
        head = head.push(item);
    }
    let head = container(head)
        .height(Length::Fixed(44.0))
        .padding(Padding {
            top: SP2,
            right: SP2,
            bottom: SP2,
            left: SP4,
        })
        .align_y(Vertical::Center);
    let body = container(body).padding(Padding {
        top: 0.0,
        right: side,
        bottom: SP4,
        left: side,
    });
    container(super::surface::card_body(column![head, body])).style(move |_| own_card_style(&look))
}

/// An anchor card around `content`, padded 20. At most two per page.
pub fn anchor<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let look = *look;
    container(content)
        .padding(SP5)
        .style(move |_| anchor_style(&look))
}

/// What a tile sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    /// Recessed, inside a plain card.
    Well,
    /// Slightly raised, inside a plain card.
    Raised,
    /// Inside an anchor card.
    Anchor,
}

/// A 12 px tile inside a card (cards never nest).
pub fn tile<'a, M: 'a>(
    look: &Look,
    kind: Tile,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let look = *look;
    container(content)
        .padding(Padding::from([SP3, 14.0]))
        .style(move |_| {
            let (bg, edge) = match kind {
                Tile::Well => (look.p.well, look.line),
                Tile::Raised => (alpha(look.p.text, 4.0), look.line),
                Tile::Anchor => (look.anchor_fill, look.anchor_line),
            };
            container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: edge,
                    width: 1.0,
                    radius: R_TILE.into(),
                },
                ..container::Style::default()
            }
        })
}

/// A filled row of a popup or dialog list: no edge, the fill is what sets it apart.
pub fn slab<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.well)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

/// A whole card that is one target: theme cards, kanban cards, mission tasks.
pub fn card_button<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    selected: bool,
    attention: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .padding(SP4)
        .on_press(on_press)
        .style(move |_, status| {
            let base = card_style(&look);
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            let pressed = matches!(status, iced::widget::button::Status::Pressed);
            let bg = if attention {
                look.needs_soft
            } else if pressed {
                match look.glass {
                    Some(glass) => Color {
                        a: glass.card.a + 0.06,
                        ..glass.card
                    },
                    None => mix(look.p.text, look.p.surface, 4.0),
                }
            } else {
                look.card_fill()
            };
            let (edge, width) = if selected && look.sharp() {
                (look.accent_ink, 3.0)
            } else if selected {
                (look.focus, 1.0)
            } else if attention {
                (alpha(look.p.needs, 45.0), 1.0)
            } else if hovered {
                (look.line_strong, 1.0)
            } else {
                (look.line, 1.0)
            };
            iced::widget::button::Style {
                background: Some(Background::Color(bg)),
                text_color: look.p.text,
                border: Border {
                    color: edge,
                    width,
                    radius: R_CARD.into(),
                },
                shadow: base.shadow,
                ..iced::widget::button::Style::default()
            }
        })
        .into()
}

/// A 1 px horizontal rule where two regions meet.
pub fn seam<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let look = *look;
    container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .style(move |_| seam_style(&look))
        .into()
}

/// The fill of a seam. On Lantern bars and regions meet without a rule; only a divider inside a card is drawn.
fn seam_style(look: &Look) -> container::Style {
    let hidden = look.p.lantern.is_some() && !super::surface::in_card();
    container::Style {
        background: (!hidden).then_some(Background::Color(look.seam)),
        ..container::Style::default()
    }
}

/// The gap above or below a draggable card, marked while the dragged one would land there.
pub fn drop_slot<'a, M: 'a>(look: &Look, marked: bool) -> Element<'a, M> {
    let color = if marked {
        look.p.accent
    } else {
        Color::TRANSPARENT
    };
    container(Space::new().width(Length::Fill).height(Length::Fixed(2.0)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .into()
}

/// A 1 px horizontal line in `color`.
pub(crate) fn rule<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .into()
}

/// A 1 px vertical rule where two regions meet.
pub fn seam_v<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let look = *look;
    container(Space::new().width(Length::Fixed(1.0)).height(Length::Fill))
        .style(move |_| seam_style(&look))
        .into()
}

/// A region with a flat background colour (bars, sidebar, page canvas).
pub fn region<'a, M: 'a>(
    color: Color,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    container(content).style(move |_| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    })
}

/// The speech bubble: the one white surface on a page. With a message it is a button that goes there.
pub fn speech<'a, M: Clone + 'a>(
    look: &Look,
    words: impl Into<String>,
    on_press: Option<M>,
) -> Element<'a, M> {
    let ink = Color::from_rgb8(0x1d, 0x1a, 0x17);
    let text =
        super::typo::plain(Role::Body, words.into()).wrapping(iced::widget::text::Wrapping::Word);
    let radius = iced::border::Radius {
        top_left: R_POP,
        top_right: R_POP,
        bottom_right: R_MICRO,
        bottom_left: R_POP,
    };
    let look = *look;
    super::press::press(container(text).max_width(220.0))
        .padding(Padding::from([10.0, 14.0]))
        .on_press_maybe(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(match status {
                iced::widget::button::Status::Hovered => Color::from_rgb8(0xf1, 0xf3, 0xf6),
                iced::widget::button::Status::Pressed => Color::from_rgb8(0xe6, 0xe9, 0xee),
                _ => Color::WHITE,
            })),
            text_color: ink,
            border: Border {
                radius,
                ..Border::default()
            },
            shadow: shadow(
                alpha(Color::BLACK, if look.light { 18.0 } else { 50.0 }),
                8.0,
                20.0,
            ),
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// A flat fill behind `content`, with the card's round corners at its top, its bottom or both.
pub fn filled<'a, M: 'a>(
    color: iced::Color,
    content: impl Into<iced::Element<'a, M>>,
    top: bool,
    bottom: bool,
) -> iced::Element<'a, M> {
    let round = |on: bool| if on { super::tokens::R_CARD } else { 0.0 };
    let radius = iced::border::Radius::default()
        .top(round(top))
        .bottom(round(bottom));
    iced::widget::container(content)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                radius,
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// The card a request floats on above the window.
pub fn floating_card<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .padding(super::tokens::SP4)
        .width(Length::Fixed(width))
        .style(move |_| overlay_style(&look, super::tokens::R_CARD))
        .into()
}
