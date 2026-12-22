//! The terminal pane: an elevated frame on the terminal background with a 36 px header. The
//! focused pane's header takes the anchor gradient, so focus reads the same as Home's anchor cards.

use super::card::{anchor_style, card_style};
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use crate::frame::model::State;
use iced::border::Radius;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Element, Length, Padding};

/// The pane header's height.
pub const PANE_HEADER: f32 = 36.0;
/// The height of an agent pane's footer.
pub const PANE_FOOT: f32 = 28.0;

/// The state pill's height.
const STATE_HEIGHT: f32 = 22.0;
/// The state pill's side padding.
pub const STATE_PAD: f32 = 8.0;

/// The pane title: `card_title`, anchor ink when focused, never wrapping.
pub fn pane_title<'a>(
    look: &Look,
    focused: bool,
    title: impl Into<String>,
) -> iced::widget::Text<'a> {
    line(
        look,
        Role::CardTitle,
        if focused { Ink::Anchor } else { Ink::Text },
        title.into(),
    )
}

/// A pane header: `lead` items (mark, title, chips), flexible space, then `trailing` buttons.
/// Pressing the header sends `on_focus`.
pub fn pane_header<'a, M: Clone + 'a>(
    look: &Look,
    focused: bool,
    lead: Vec<Element<'a, M>>,
    trailing: Vec<Element<'a, M>>,
    on_focus: M,
) -> Element<'a, M> {
    let mut bar = row![].spacing(SP2).align_y(iced::Alignment::Center);
    for item in lead {
        bar = bar.push(item);
    }
    bar = bar.push(Space::new().width(Length::Fill));
    for item in trailing {
        bar = bar.push(item);
    }
    let look = *look;
    let top = Radius {
        top_left: R_CARD - 1.0,
        top_right: R_CARD - 1.0,
        bottom_left: 0.0,
        bottom_right: 0.0,
    };
    let face = container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(PANE_HEADER))
        .align_y(iced::alignment::Vertical::Center)
        .padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 0.0,
            left: 10.0,
        })
        .style(move |_| {
            let mut style = if focused {
                anchor_style(&look)
            } else {
                container::Style {
                    background: Some(Background::Color(look.p.raised)),
                    ..container::Style::default()
                }
            };
            style.border = Border {
                radius: top,
                ..Border::default()
            };
            style.shadow = iced::Shadow::default();
            style
        });
    super::press::press(face)
        .padding(0)
        .width(Length::Fill)
        .on_press(on_focus)
        .into()
}

/// A session's state in a pane header: a pill with a dot (a ring while idle) and its word, tinted
/// while the session works or waits. Without the word, the pill says it in a tooltip.
pub fn state_mark<'a, M: 'a>(look: &Look, state: State, worded: bool) -> Element<'a, M> {
    let color = match state {
        State::Needs => look.p.needs,
        State::Working => look.p.working,
        State::Done => look.p.done,
        State::Exited => look.p.err,
        State::Idle => look.p.text3,
    };
    let hollow = state == State::Idle;
    let word = worded.then(|| state.label());
    let dot = container(Space::new())
        .width(Length::Fixed(8.0))
        .height(Length::Fixed(8.0))
        .style(move |_| container::Style {
            background: (!hollow).then_some(Background::Color(color)),
            border: Border {
                color,
                width: 1.5,
                radius: R_PILL.into(),
            },
            ..container::Style::default()
        });
    let fill = if hollow {
        alpha(look.p.text, 7.0)
    } else {
        alpha(color, 14.0)
    };
    let mut content = row![dot]
        .spacing(SP1 + 2.0)
        .align_y(iced::Alignment::Center);
    if let Some(word) = word {
        content = content.push(line(look, Role::Secondary, Ink::Text2, word));
    }
    let pill = container(content)
        .height(Length::Fixed(STATE_HEIGHT))
        .padding(Padding::from([0.0, STATE_PAD]))
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    match word {
        None => super::tip_on(look, pill, state.label()),
        Some(_) => pill.into(),
    }
}

/// The pane frame: header over body, on the terminal background, radius 18. A focused pane gets
/// a stronger ring; an ended one a needs-you ring. `picture` is the dim in percent when a
/// background picture shows behind the panes: the pane then takes 55% of the surface and the
/// terminal ground takes the dim, as Electron lays them over the picture.
pub fn pane_frame<'a, M: 'a>(
    look: &Look,
    focused: bool,
    ended: bool,
    header: Element<'a, M>,
    body: Element<'a, M>,
    size: (f32, f32),
    picture: Option<u8>,
) -> Element<'a, M> {
    let look = *look;
    let body: Element<'a, M> = match picture {
        Some(dim) => container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(alpha(
                    look.p.terminal.background,
                    f32::from(dim),
                ))),
                // Clipping is square, so the ground carries the frame's round corners itself.
                border: Border {
                    radius: Radius {
                        top_left: 0.0,
                        top_right: 0.0,
                        bottom_left: R_CARD - 1.0,
                        bottom_right: R_CARD - 1.0,
                    },
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into(),
        None => body,
    };
    let frame = if picture.is_some() {
        alpha(look.p.surface, 55.0)
    } else {
        look.p.well
    };
    container(column![header, body])
        .width(Length::Fixed(size.0))
        .height(Length::Fixed(size.1))
        .clip(true)
        .style(move |_| {
            let mut style = card_style(&look);
            style.background = Some(Background::Color(frame));
            style.text_color = Some(look.p.term_fg);
            style.border.color = if ended {
                look.needs_ring
            } else if focused {
                look.pane_ring
            } else {
                look.ring
            };
            style
        })
        .into()
}
