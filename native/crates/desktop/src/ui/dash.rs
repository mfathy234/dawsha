//! The Home board's surfaces: cards that fill their grid cell, the header, its count pills and the handles that
//! move a card.

use super::bar::{bar, BarSize, Level};
use super::card::card_style;
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::gradient::Linear;
use iced::mouse;
use iced::widget::{column, container, mouse_area, row, Space};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length, Padding};

pub use super::dash_anchor::*;
pub use super::dash_data::*;

const HEAD: f32 = 48.0;

pub(super) fn edge(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.0,
        radius: radius.into(),
    }
}

/// A dot in the colour of a state, before large words.
pub fn state_dot<'a, M: 'a>(color: Color) -> Element<'a, M> {
    super::http_kit::fill(color, R_PILL, Space::new())
        .width(Length::Fixed(10.0))
        .height(Length::Fixed(10.0))
        .into()
}

/// A card that fills its cell: the head with its title and tools, then the body.
pub fn panel_card<'a, M: 'a>(
    look: &Look,
    handle: Option<Element<'a, M>>,
    title: impl Into<String>,
    tools: Vec<Element<'a, M>>,
    body: impl Into<Element<'a, M>>,
    dashed: bool,
) -> Element<'a, M> {
    let look = *look;
    let mut head = row![].spacing(SP2).align_y(Vertical::Center);
    if let Some(handle) = handle {
        head = head.push(handle);
    }
    head = head.push(
        container(line(&look, Role::CardTitle, Ink::Text, title.into()))
            .width(Length::Fill)
            .clip(true),
    );
    for tool in tools {
        head = head.push(tool);
    }
    let head = container(head)
        .height(Length::Fixed(HEAD))
        .align_y(Vertical::Center)
        .padding(Padding {
            left: SP4,
            right: SP3,
            ..Padding::ZERO
        });
    let inside = column![head, container(body).height(Length::Fill)];
    container(inside)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .clip(true)
        .style(move |_| {
            let mut style = card_style(&look);
            if dashed {
                style.border.color = look.p.accent;
            }
            style
        })
        .into()
}

/// A bare surface card filling its cell, for one agent's limit. Inside another card it is not `framed`.
pub fn plain_card<'a, M: 'a>(
    look: &Look,
    framed: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    card_of(look, framed, Length::Fill, content.into())
}

/// [`plain_card`] as high as its content.
pub fn fit_card<'a, M: 'a>(
    look: &Look,
    framed: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    card_of(look, framed, Length::Shrink, content.into())
}

fn card_of<'a, M: 'a>(
    look: &Look,
    framed: bool,
    height: Length,
    content: Element<'a, M>,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .height(height)
        .padding(Padding::from([SP3, SP4]))
        .align_y(Vertical::Center)
        .clip(true)
        .style(move |_| {
            if framed {
                card_style(&look)
            } else {
                container::Style::default()
            }
        })
        .into()
}

pub(super) fn dot<'a, M: 'a>(color: Color, side: f32) -> Element<'a, M> {
    super::blocks::swatch(color, side, side, R_PILL)
}

/// A count in the header: an outlined pill with a state dot, the number bold. Quiet while the count is zero.
pub fn pulse_pill<'a, M: 'a>(
    look: &Look,
    color: Color,
    count: usize,
    words: &'static str,
    attention: bool,
) -> Element<'a, M> {
    let look = *look;
    let live = count > 0;
    let number = line(
        &look,
        Role::CardTitle,
        if live { Ink::Text } else { Ink::Text2 },
        count.to_string(),
    );
    let content = row![
        dot(alpha(color, if live { 100.0 } else { 45.0 }), 8.0),
        number,
        line(&look, Role::Secondary, Ink::Text3, words)
    ]
    .spacing(6)
    .align_y(Vertical::Center);
    container(content)
        .height(Length::Fixed(H_MD))
        .padding(Padding::from([0.0, SP3]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(alpha(look.p.surface, 70.0))),
            border: edge(
                if attention && live {
                    alpha(color, 45.0)
                } else {
                    look.line
                },
                R_PILL,
            ),
            ..container::Style::default()
        })
        .into()
}

/// A striped bar inside a round edge, so no stripe shows past the ends.
pub fn edged_bar<'a, M: 'a>(
    look: &Look,
    value: Option<f32>,
    size: BarSize,
    level: Level,
    on_dark: bool,
) -> Element<'a, M> {
    let line = if on_dark {
        alpha(Color::WHITE, 14.0)
    } else {
        look.line_strong
    };
    container(bar(look, value, size, level, on_dark))
        .padding(1)
        .style(move |_| container::Style {
            border: edge(line, R_PILL),
            ..container::Style::default()
        })
        .into()
}

/// The handle a card is dragged by while Home is customized.
pub fn drag_handle<'a, M: Clone + 'a>(look: &Look, on_start: M, on_drop: M) -> Element<'a, M> {
    let face = container(super::icon_sized(super::icons::GRIP, ICON_SM, look.p.text3))
        .center_x(Length::Fixed(H_SM))
        .center_y(Length::Fixed(H_SM));
    mouse_area(super::button::tip_on(look, face, "Drag to move"))
        .on_press(on_start)
        .on_release(on_drop)
        .interaction(mouse::Interaction::Grab)
        .into()
}

/// The outline of the card the keys move and resize.
pub fn picked_ring<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let color = look.p.accent;
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                color,
                width: 3.0,
                radius: R_CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Says which card the pointer is over while another is dragged.
pub fn drop_zone<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    on_enter: M,
    on_drop: M,
) -> Element<'a, M> {
    mouse_area(content)
        .on_enter(on_enter)
        .on_release(on_drop)
        .into()
}

/// A gradient box inside the pull request card.
pub fn tinted_box<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([10.0, SP3]))
        .style(move |_| {
            let gradient = Linear::new(Degrees(135.0))
                .add_stop(0.0, look.accent_soft)
                .add_stop(1.0, look.p.surface);
            container::Style {
                background: Some(Background::Gradient(Gradient::Linear(gradient))),
                border: edge(look.line, R_TILE),
                ..container::Style::default()
            }
        })
        .into()
}

/// One coming event: its time, what it is and a line of detail; the first has an accent edge.
pub fn slot_box<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    first: bool,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(SP2)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.well)),
            border: edge(
                if first {
                    alpha(look.p.accent, 40.0)
                } else {
                    look.line
                },
                R_TILE,
            ),
            ..container::Style::default()
        })
        .into()
}

/// Home's header: a title over its date, the trailing controls and a soft wash from the two top corners.
pub fn page_header<'a, M: 'a>(
    look: &Look,
    title: &'static str,
    date: String,
    trailing: Vec<Element<'a, M>>,
    stacked: bool,
) -> Element<'a, M> {
    let words = column![
        line(look, Role::Display, Ink::Text, title),
        line(look, Role::Secondary, Ink::Text2, date)
    ]
    .spacing(SP1);
    // A narrow page puts what follows the greeting on a line of its own.
    let head: Element<'a, M> = if stacked {
        let tools = trailing
            .into_iter()
            .fold(row![].spacing(SP2), |line, item| line.push(item))
            .align_y(Vertical::Center);
        column![words, tools].spacing(SP3).into()
    } else {
        let line = row![container(words).width(Length::Fill)].spacing(SP2);
        trailing
            .into_iter()
            .fold(line, |line, item| line.push(item))
            .align_y(Vertical::Center)
            .into()
    };
    let ground = look.p.bg;
    let wash = Linear::new(Degrees(100.0))
        .add_stop(0.0, mix(look.p.accent, ground, 9.0))
        .add_stop(0.34, ground)
        .add_stop(0.7, ground)
        .add_stop(1.0, mix(look.p.working, ground, 6.0));
    let seam = look.line;
    column![
        container(head)
            .padding(Padding::from([0.0, SP6]))
            .width(Length::Fill)
            .height(Length::Fixed(if stacked { 124.0 } else { 96.0 }))
            .align_y(Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Gradient(Gradient::Linear(wash))),
                ..container::Style::default()
            }),
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(seam)),
                ..container::Style::default()
            })
    ]
    .into()
}
