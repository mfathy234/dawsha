//! The parts of the "Try Lantern" offer: a small live picture of Home in a look, and the bar shown while trying it.

use super::ambient::{light, Mood, Scene};
use super::blocks::swatch;
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{t, tc, Role};
use crate::theme::Palette;
use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, stack, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

const PICTURE_H: f32 = 160.0;
const COLUMNS: [f32; 9] = [6.0, 9.0, 6.0, 15.0, 19.0, 12.0, 25.0, 30.0, 38.0];
const RING: f32 = 2.0;

fn line<'a, M: 'a>(color: Color, width: f32, height: f32) -> Element<'a, M> {
    swatch(color, width, height, height / 2.0)
}

fn small_card<'a, M: 'a>(look: &Look, body: Element<'a, M>) -> container::Container<'a, M> {
    let look = *look;
    container(body)
        .padding(SP2)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.card_fill())),
            border: Border {
                radius: R_BADGE.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

fn limit<'a, M: 'a>(look: &Look, fill: Color, share: f32) -> Element<'a, M> {
    const WIDE: f32 = 56.0;
    let column = column![
        line(look.p.text, 20.0, 6.0),
        stack![
            line(look.fill_neutral, WIDE, 4.0),
            line(fill, WIDE * share, 4.0)
        ]
    ]
    .spacing(SP2);
    small_card(look, column.into())
        .width(Length::Fixed(WIDE + 2.0 * SP2))
        .into()
}

/// Home in `theme`, small: the light, the status line, two limits and the day's columns, in the look's own colours.
fn home<'a, M: 'a>(theme: Palette) -> Element<'a, M> {
    let look = Look::new(theme);
    let status = row![
        line(look.second_fill, 6.0, 6.0),
        t(&look, Role::Label, "1 needs you"),
        tc(&look, Role::Label, Ink::Text2, "2 working")
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let top = COLUMNS.iter().copied().fold(0.0, f32::max);
    let mut columns = row![].spacing(SP1).align_y(Vertical::Bottom);
    for height in COLUMNS {
        let color = if height == top {
            look.p.accent
        } else {
            alpha(look.key, 45.0)
        };
        columns = columns.push(swatch(color, 12.0, height, 3.0));
    }
    let chart = small_card(&look, columns.into())
        .height(Length::Fill)
        .align_y(Vertical::Bottom);
    let limits = column![
        limit(&look, look.second_fill, 0.98),
        limit(&look, look.p.accent, 0.42)
    ]
    .spacing(SP2);
    let page = container(
        column![
            status,
            Space::new().height(SP2),
            row![limits, chart].spacing(SP2)
        ]
        .spacing(SP2),
    )
    .padding(SP4);
    let scene = Scene {
        home: true,
        mood: Mood::Needs,
    };
    stack![light(&look, scene, R_TILE), page]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A picture of Home in `theme` with its name under it, to press. The chosen one stands in a ring.
pub fn look_card<'a, M: Clone + 'a>(
    look: &Look,
    theme: Palette,
    name: &'static str,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let ring = if chosen {
        look.p.text
    } else {
        Color::TRANSPARENT
    };
    let picture = container(home(theme))
        .width(Length::Fill)
        .height(Length::Fixed(PICTURE_H))
        .padding(RING + SP_H)
        .style(move |_| container::Style {
            border: Border {
                color: ring,
                width: RING,
                radius: (R_TILE + RING + SP_H).into(),
            },
            ..container::Style::default()
        });
    let body = column![
        picture,
        container(t(look, Role::Label, name)).padding(Padding::from([0.0, RING + SP_H]))
    ]
    .spacing(SP2);
    super::press::press(body)
        .width(Length::Fill)
        .padding(0)
        .on_press(on_press)
        .style(|_, _| button::Style::default())
        .into()
}

/// The offer's frame: a large heading, what it shows and its answers along the bottom.
pub fn offer_frame<'a, M: 'a>(
    look: &Look,
    title: &'static str,
    body: Element<'a, M>,
    actions: Element<'a, M>,
    width: f32,
) -> Element<'a, M> {
    let look = *look;
    container(
        column![
            t(&look, Role::PageTitle, title),
            Space::new().height(SP1),
            body,
            Space::new().height(SP6),
            actions
        ]
        .width(Length::Fill),
    )
    .width(Length::Fixed(width))
    .padding(SP7)
    .style(move |_| super::card::dialog_style(&look))
    .into()
}

/// The bar at the bottom while a look is being tried: what is on, a hint and the two answers.
pub fn trial_bar<'a, M: 'a>(
    look: &Look,
    title: &'static str,
    hint: &'static str,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let words = row![
        t(&look, Role::Label, title),
        tc(&look, Role::Secondary, Ink::Text2, hint)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let mut bar = row![words, Space::new().width(SP4)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    for action in actions {
        bar = bar.push(action);
    }
    let card = container(bar)
        .padding(Padding {
            left: SP6,
            ..Padding::from(SP3)
        })
        .style(move |_| super::menu::toast_style(&look));
    container(super::enter::enter(
        iced::widget::opaque(card),
        super::motion::ARRIVE_RISE,
        super::motion::ARRIVE,
    ))
    .center_x(Length::Fill)
    .align_bottom(Length::Fill)
    .padding(SP6)
    .into()
}
