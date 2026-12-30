//! The surfaces of the Orchestrator's page: its cards, the columns of a run's line, a task's card, the tick box of
//! the inbox and a picture with its placeholder. Fills set them apart; none has an edge.

use super::look::alpha;
use super::press::press;
use super::tokens::{ICON_LG, ICON_SM, R_BADGE, R_CONTROL, R_POP, R_TILE, SP2, SP3};
use super::{icons, Ink, Look};
use iced::widget::button::{Status, Style};
use iced::widget::image::Handle;
use iced::widget::{container, image, Space};
use iced::{Border, Color, ContentFit, Element, Length, Padding, Theme};

/// The corner of a column of the line.
const R_STATION: f32 = 16.0;
const TICK: f32 = 20.0;
const DOT: f32 = 8.0;
/// The gutter of a card: 12 above and below, 14 at the sides.
const CARD_SIDE: f32 = 14.0;
/// The gutter of a task's card.
const TICKET: f32 = 10.0;

fn flat(fill: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(fill.into()),
        border: iced::border::rounded(radius),
        ..container::Style::default()
    }
}

fn pressed(rest: Option<Color>, over: Color, radius: f32) -> impl Fn(&Theme, Status) -> Style {
    move |_, status| Style {
        background: match status {
            Status::Hovered | Status::Pressed => Some(over.into()),
            _ => rest.map(Into::into),
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..Style::default()
    }
}

/// A card of the page: a soft fill the width of its place.
pub fn card<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
) -> container::Container<'a, M> {
    let (fill, ink) = (look.fill_neutral, look.p.text);
    container(super::surface::card_body(content))
        .width(Length::Fill)
        .padding(Padding::from([SP3, CARD_SIDE]))
        .style(move |_| container::Style {
            text_color: Some(ink),
            ..flat(fill, R_POP)
        })
}

/// One column of a run's line. The last one, the person's own, takes the needs-you tint.
pub fn station<'a, M: 'a>(
    look: &Look,
    yours: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = if yours {
        look.needs_soft
    } else {
        look.fill_neutral
    };
    let ink = look.p.text;
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(SP3)
        .style(move |_| container::Style {
            text_color: Some(ink),
            ..flat(fill, R_STATION)
        })
        .into()
}

/// A task's card in its column. With `on_press` the whole card is one target.
pub fn ticket<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    on_press: Option<M>,
) -> Element<'a, M> {
    // A pale card stands out by being lighter than its column, a dark one by being deeper.
    let rest = if look.light {
        look.p.pop
    } else {
        super::look::mix(look.p.well, look.p.pop, 55.0)
    };
    let over = super::look::mix(look.p.text, rest, 6.0);
    press(content)
        .width(Length::Fill)
        .padding(TICKET)
        .on_press_maybe(on_press)
        .row()
        .ring(R_TILE)
        .style(pressed(Some(rest), over, R_TILE))
        .into()
}

/// The quiet line across the page's foot: what went back last.
pub fn strip<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let (fill, ink) = (look.fill_neutral, look.p.text);
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .style(move |_| container::Style {
            text_color: Some(ink),
            ..flat(fill, R_TILE)
        })
        .into()
}

/// The tick box of an inbox item.
pub fn tick<'a, M: 'a>(look: &Look, on: bool) -> Element<'a, M> {
    if look.sharp() {
        return super::paper::tick(look, on);
    }
    let fill = if on {
        look.p.accent
    } else {
        alpha(look.p.text, 12.0)
    };
    let mark: Element<'a, M> = if on {
        super::icon_sized(icons::CHECK, ICON_SM, look.p.on_accent)
    } else {
        Space::new().into()
    };
    container(mark)
        .center_x(Length::Fixed(TICK))
        .center_y(Length::Fixed(TICK))
        .style(move |_| flat(fill, R_BADGE))
        .into()
}

/// One item of the inbox: the whole row ticks it, and a ticked row takes the soft accent.
pub fn pick_row<'a, M: Clone + 'a>(
    look: &Look,
    picked: bool,
    content: impl Into<Element<'a, M>>,
    on_press: M,
) -> Element<'a, M> {
    let (rest, over) = if picked {
        (Some(look.accent_soft), look.accent_soft_hover)
    } else {
        (None, look.hover)
    };
    press(content)
        .width(Length::Fill)
        .padding(Padding::from([9.0, SP3]))
        .on_press(on_press)
        .row()
        .ring(R_TILE)
        .style(pressed(rest, over, R_TILE))
        .into()
}

/// The small round mark before a column's name.
pub fn dot<'a, M: 'a>(colour: Color) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fixed(DOT))
        .height(Length::Fixed(DOT))
        .style(move |_| flat(colour, DOT / 2.0))
        .into()
}

/// The colour of a column's mark: reached, the person's own, or not there yet.
pub fn dot_colour(look: &Look, reached: bool, yours: bool) -> Color {
    if yours {
        look.second_fill
    } else if reached {
        look.p.accent
    } else {
        look.p.text3
    }
}

/// The steps of a finding, in the mono face on the window's ground.
pub fn steps<'a, M: 'a>(look: &Look, words: impl Into<String>) -> Element<'a, M> {
    let fill = look.p.bg;
    container(super::mono_block(look, Ink::Text2, words))
        .width(Length::Fill)
        .padding(Padding::from([10.0, CARD_SIDE]))
        .style(move |_| flat(fill, R_TILE - 2.0))
        .into()
}

/// A kept picture `height` tall across its place; a plain block stands in while there is none.
pub fn picture<'a, M: Clone + 'a>(
    look: &Look,
    held: Option<Handle>,
    height: f32,
    on_press: Option<M>,
) -> Element<'a, M> {
    let fill = look.fill_neutral;
    let face: Element<'a, M> = match held {
        Some(handle) => image(handle)
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .content_fit(ContentFit::Cover)
            .border_radius(R_CONTROL)
            .into(),
        None => container(super::icon_ink(look, icons::EYE, ICON_LG, Ink::Text3))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(height))
            .style(move |_| flat(fill, R_CONTROL))
            .into(),
    };
    match on_press {
        Some(message) => press(face)
            .width(Length::Fill)
            .padding(0.0)
            .on_press(message)
            .ring(R_CONTROL)
            .into(),
        None => face,
    }
}

/// A picture shown large, whole, at most `height` tall.
pub fn picture_large<'a, M: 'a>(look: &Look, held: Option<Handle>, height: f32) -> Element<'a, M> {
    let fill = look.p.well;
    let face: Element<'a, M> = match held {
        Some(handle) => image(handle)
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .content_fit(ContentFit::ScaleDown)
            .into(),
        None => container(super::icon_ink(look, icons::EYE, ICON_LG, Ink::Text3))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(height))
            .into(),
    };
    container(face)
        .width(Length::Fill)
        .padding(SP2)
        .style(move |_| flat(fill, R_TILE))
        .into()
}

/// A name said strongly, then what happened to it, as one wrapping line.
pub fn said<'a, M: 'a>(look: &Look, name: String, words: String) -> Element<'a, M> {
    let (size, line, font) = super::Role::Body.metrics();
    let strong = iced::widget::span(format!("{name} "))
        .color(look.p.text)
        .font(super::typo::font_for(&name, super::fonts::ui_semi()));
    let rest = iced::widget::span(words.clone())
        .color(look.p.text)
        .font(super::typo::font_for(&words, font));
    iced::widget::rich_text::<(), M, _, _>([strong, rest])
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(line.into()))
        .font(font)
        .width(Length::Fill)
        .into()
}
