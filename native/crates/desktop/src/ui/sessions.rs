//! The Sessions layouts' own surfaces: board columns and cards, the session tab strip, the dim
//! over unfocused panes and the address shown under a hyperlink.

use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::widget::{container, mouse_area, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding, Shadow, Vector};

fn filled(fill: Color, radius: f32, edge: Option<Color>) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge.unwrap_or(Color::TRANSPARENT),
            width: if edge.is_some() { 1.0 } else { 0.0 },
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

/// A board column: Dawsha 1's soft tray with a hairline.
pub fn column_tray<'a, M: 'a>(
    look: &Look,
    drop_target: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = if drop_target {
        mix(look.p.accent, look.p.surface, 10.0)
    } else {
        mix(look.p.text, look.p.surface, 3.0)
    };
    let edge = look.line;
    container(content)
        .padding(Padding {
            top: 10.0,
            right: 1.0,
            bottom: 1.0,
            left: 1.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| filled(fill, 16.0, Some(edge)))
        .into()
}

/// How a board card stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardMood {
    /// An ordinary card.
    Plain,
    /// The session waits for the person.
    Needs,
    /// The card's session is open beside the board.
    Peeked,
}

/// A session card: a click sends `on_click`; `dragged` holds what a drag sends as it starts and ends.
pub fn board_card<'a, M: Clone + 'a>(
    look: &Look,
    mood: CardMood,
    content: impl Into<Element<'a, M>>,
    on_click: M,
    dragged: Option<(M, M)>,
) -> Element<'a, M> {
    let look = *look;
    let (fill, edge) = match mood {
        CardMood::Plain => (look.p.surface, look.line),
        CardMood::Needs => (
            mix(look.p.needs, look.p.surface, 12.0),
            alpha(look.p.needs, 45.0),
        ),
        CardMood::Peeked => (mix(look.p.accent, look.p.surface, 10.0), look.line),
    };
    let face = container(content)
        .padding(SP3)
        .width(Length::Fill)
        .style(move |_| {
            let mut style = filled(fill, R_TILE, Some(edge));
            style.shadow = Shadow {
                color: alpha(look.shadow, if look.light { 8.0 } else { 18.0 }),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 8.0,
            };
            style
        });
    let clicked = on_click.clone();
    let face: Element<'a, M> = if mood == CardMood::Plain {
        let tint = alpha(look.p.text, 4.0);
        let lit = container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| filled(tint, R_TILE, None));
        iced::widget::hover(face, lit)
    } else {
        face.into()
    };
    let face = mouse_area(face).interaction(iced::mouse::Interaction::Pointer);
    let mut area = super::drag::drag(face).on_click(on_click);
    if let Some((start, drop)) = dragged {
        area = area.source(start, drop);
    }
    super::focus::stop(area)
        .radius(R_TILE)
        .press(move || vec![clicked.clone()])
        .into()
}

/// Quiet monospace output inside a card: a permission question or the last lines.
pub fn card_well<'a, M: 'a>(look: &Look, lines: String) -> Element<'a, M> {
    let fill = look.p.bg;
    // Terminal lines arrive cut to the card; a sentence of our own wraps instead of being cut.
    let words = line(look, Role::MonoSm, Ink::Text2, lines)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(Length::Fill);
    container(words)
        .padding(Padding::from([SP2, SP2]))
        .width(Length::Fill)
        .clip(true)
        .style(move |_| filled(fill, R_CONTROL, None))
        .into()
}

/// The hint of an empty column: a faint well, so the column still reads as a place for cards.
pub fn column_hint<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = alpha(look.p.text, 3.0);
    container(content)
        .padding(Padding::from([SP3, SP2]))
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .style(move |_| filled(fill, R_TILE, None))
        .into()
}

/// One tab of the session strip. The open one has `ground`, the colour of the pane it runs into.
pub fn strip_tab<'a, M: Clone + 'a>(
    look: &Look,
    ground: Option<Color>,
    width: f32,
    content: Element<'a, M>,
    close: Option<Element<'a, M>>,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let selected = ground.is_some();
    // On Cork board the open tab is a sticky note, as every chosen thing is there.
    let note = look.stuff == Some(crate::ui::paper::Stuff::Cork);
    let ground = ground.map(|ground| match look.stuff {
        _ if note => look.tab_fill,
        Some(crate::ui::paper::Stuff::News) => look.p.accent,
        Some(crate::ui::paper::Stuff::Pixel) => look.p.surface,
        _ => ground,
    });
    let end = if close.is_some() { SP1 } else { SP3 };
    let label = super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center)
            .clip(true),
    )
    .row()
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top: 0.0,
        right: end,
        bottom: 0.0,
        left: SP3,
    })
    .on_press(on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: (!selected && status == iced::widget::button::Status::Hovered)
            .then_some(Background::Color(look.hover)),
        text_color: match selected {
            true if look.news() => look.p.on_accent,
            true => look.p.text,
            false => look.p.text2,
        },
        border: Border {
            radius: R_CONTROL.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    });
    let mut face = row![label].align_y(iced::Alignment::Center);
    if let Some(close) = close {
        face = face.push(close).push(Space::new().width(SP1));
    }
    container(face)
        .width(Length::Fixed(width))
        .height(Length::Fixed(H_XL))
        .style(move |_| container::Style {
            background: ground.map(Background::Color),
            border: Border {
                radius: iced::border::Radius {
                    top_left: if note { 2.0 } else { R_TAB },
                    top_right: if note { 2.0 } else { R_TAB },
                    bottom_right: 0.0,
                    bottom_left: 0.0,
                },
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The dim over the body of a session that is not being worked in (dark themes only).
pub fn dim_over<'a, M: 'a>(look: &Look) -> Option<Element<'a, M>> {
    if look.light {
        return None;
    }
    let shade = alpha(look.p.well, 28.0);
    Some(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| {
                let mut style = filled(shade, 0.0, None);
                style.border.radius = iced::border::Radius {
                    top_left: 0.0,
                    top_right: 0.0,
                    bottom_left: R_CARD,
                    bottom_right: R_CARD,
                };
                style
            })
            .into(),
    )
}

/// A hyperlink's real address, shown by the pointer.
pub fn address_tip<'a, M: 'a>(look: &Look, address: String) -> Element<'a, M> {
    let look = *look;
    container(line(&look, Role::Secondary, Ink::Text, address))
        .padding(Padding::from([4.0, 8.0]))
        .style(move |_| super::card::overlay_style(&look, R_CONTROL))
        .into()
}

/// The Side panel's card: a head, its tabs, a scrolling body and the edge that resizes it.
pub fn side_card<'a, M: Clone + 'a>(
    look: &Look,
    head: Element<'a, M>,
    tabs: Element<'a, M>,
    body: Element<'a, M>,
) -> Element<'a, M> {
    let (surface, edge) = (look.p.surface, look.ringed(R_CARD));
    let col = iced::widget::column![
        container(head)
            .height(Length::Fixed(44.0))
            .padding(Padding {
                top: 0.0,
                right: SP2,
                bottom: 0.0,
                left: SP4,
            })
            .align_y(iced::alignment::Vertical::Center),
        tabs,
        super::card::seam(look),
        container(super::layout::named_scroll(
            look,
            super::SIDE_SCROLL,
            container(body).padding(SP3)
        ))
        .height(Length::Fill),
    ];
    container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(look.edge().1.ceil())
        .style(move |_| container::Style {
            border: edge,
            ..filled(surface, R_CARD, None)
        })
        .into()
}

/// A card surface for the folded panel's rail and the board's peek.
pub fn plain_card<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let (surface, edge, ink) = (look.p.surface, look.ringed(R_CARD), look.p.term_fg);
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(look.edge().1.ceil())
        .style(move |_| container::Style {
            text_color: Some(ink),
            border: edge,
            ..filled(surface, R_CARD, None)
        })
        .into()
}

/// A terminal in a window of its own, over a page.
pub fn terminal_window<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fixed(width))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(look.p.surface.into()),
            text_color: Some(look.p.term_fg),
            ..super::card::overlay_style(&look, R_CARD)
        })
        .into()
}

/// The strip that widens or narrows the Side panel when dragged.
pub fn resize_edge<'a, M: Clone + 'a>(press: M, release: M) -> Element<'a, M> {
    mouse_area(
        container(Space::new())
            .width(Length::Fixed(crate::theme::GAP))
            .height(Length::Fill),
    )
    .on_press(press)
    .on_release(release)
    .interaction(iced::mouse::Interaction::ResizingHorizontally)
    .into()
}

/// A board wider than its room scrolls sideways.
pub fn sideways<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    let bar = Direction::Horizontal(Scrollbar::new().width(6).scroller_width(6));
    super::layout::themed(look, iced::widget::scrollable(content).direction(bar))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A block of one colour: a cell of a layout's drawing, or the well behind a clip's text.
pub fn block<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    fill: Color,
    radius: f32,
) -> container::Container<'a, M> {
    container(content).style(move |_| filled(fill, radius, None))
}
