//! The HTTP workspace's own controls: flat fills, pill and request tabs, segmented chips, radios,
//! tree rows and the method and drop buttons, measured from the released app's stylesheet.

use super::icons::Icon;
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::{container, row, Container, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// Text in a method or status colour of the HTTP workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    /// GET and success.
    Green,
    /// POST and requests in flight.
    Blue,
    /// PUT, PATCH and redirects.
    Amber,
    /// DELETE and failures.
    Red,
    /// HEAD, OPTIONS and WebSocket.
    Purple,
    /// GraphQL.
    Pink,
}

/// The colour of `hue` in this theme.
pub fn hue(look: &Look, hue: Hue) -> Color {
    let light = look.light;
    match hue {
        Hue::Green if light => Color::from_rgb8(0x0b, 0x7a, 0x55),
        Hue::Green => look.accent_ink,
        Hue::Blue if light => Color::from_rgb8(0x1f, 0x5f, 0xbf),
        Hue::Blue => look.p.working,
        Hue::Amber if light => Color::from_rgb8(0x9a, 0x6a, 0x00),
        Hue::Amber => look.p.needs,
        Hue::Red => look.p.err,
        Hue::Purple if light => Color::from_rgb8(0x65, 0x44, 0xd4),
        Hue::Purple => Color::from_rgb8(0xc4, 0xa7, 0xff),
        Hue::Pink if light => Color::from_rgb8(0xb4, 0x23, 0x6f),
        Hue::Pink => Color::from_rgb8(0xf4, 0x72, 0xb6),
    }
}

/// The colour a request method (or `GQL`, `WS`) is written in.
pub fn method_hue(method: &str) -> Hue {
    match method.to_ascii_uppercase().as_str() {
        "GET" => Hue::Green,
        "POST" => Hue::Blue,
        "PUT" | "PATCH" => Hue::Amber,
        "DELETE" => Hue::Red,
        "GQL" | "GRAPHQL" => Hue::Pink,
        _ => Hue::Purple,
    }
}

/// A method written in its colour, in the small mono face of tabs and tree rows.
pub fn method_word<'a, M: 'a>(look: &Look, method: &str) -> Element<'a, M> {
    let short = if method.chars().count() > 5 {
        method.chars().take(3).collect::<String>()
    } else {
        method.to_owned()
    };
    line(look, Role::Caption, Ink::Text, short)
        .font(super::fonts::mono())
        .color(hue(look, method_hue(method)))
        .into()
}

/// Mono text in a hue: statuses, test marks and socket arrows.
pub fn hued<'a, M: 'a>(look: &Look, color: Hue, content: impl Into<String>) -> Element<'a, M> {
    line(look, Role::MonoSm, Ink::Text, content.into())
        .color(hue(look, color))
        .into()
}

/// A flat fill with round corners and nothing else.
pub fn fill<'a, M: 'a>(
    color: Color,
    radius: f32,
    content: impl Into<Element<'a, M>>,
) -> Container<'a, M> {
    container(content).style(move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
}

pub(super) fn face<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    height: Length,
    padding: Padding,
    on_press: Option<M>,
    (rest, hover): (Color, Color),
    radius: Radius,
    ring: Color,
) -> super::press::Press<'a, M> {
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .height(height)
    .padding(padding)
    .on_press_maybe(on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => hover,
            _ => rest,
        })),
        border: Border {
            color: ring,
            width: if ring.a > 0.0 { 1.0 } else { 0.0 },
            radius,
        },
        ..iced::widget::button::Style::default()
    })
}

/// A tab on the surface colour with a two pixel accent line along its bottom edge. The line is
/// its own layer on top: a fill behind the tab would show as a ring around it.
pub(super) fn underlined<'a, M: 'a>(
    look: &Look,
    radius: Radius,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let tab = container(content)
        .padding(Padding {
            bottom: 2.0,
            ..Padding::ZERO
        })
        .style({
            let ground = look.p.surface;
            move |_| container::Style {
                background: Some(Background::Color(ground)),
                border: Border {
                    radius,
                    ..Border::default()
                },
                ..container::Style::default()
            }
        });
    let mark = fill(look.p.accent, 1.0, Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(2.0));
    iced::widget::stack![
        tab,
        container(mark)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Vertical::Bottom)
            .padding(Padding::from([0.0, 4.0]))
    ]
    .into()
}

/// A small count in a neutral pill, as section and response tabs carry it.
pub fn count_pill<'a, M: 'a>(look: &Look, text: impl Into<String>, ink: Color) -> Element<'a, M> {
    fill(
        look.fill_neutral,
        R_PILL,
        line(look, Role::Caption, Ink::Text, text.into()).color(ink),
    )
    .height(Length::Fixed(18.0))
    .padding(Padding::from([0.0, 6.0]))
    .align_y(Vertical::Center)
    .into()
}

/// A section tab: the open one sits on the surface colour with an accent line under it.
pub fn pill_tab<'a, M: Clone + 'a>(
    look: &Look,
    leading: Option<Icon>,
    label: Option<String>,
    count: Option<Element<'a, M>>,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    let ink = if selected { look.p.text } else { look.p.text2 };
    let mut content = row![].spacing(SP1).align_y(Vertical::Center);
    if let Some(icon) = leading {
        content = content.push(super::icon_sized(icon, 15.0, ink));
    }
    if let Some(label) = label {
        content = content.push(line(look, Role::Body, Ink::Text, label).color(ink));
    }
    if let Some(count) = count {
        content = content.push(count);
    }
    let radius = Radius::from(R_TILE);
    let tab = face(
        content,
        Length::Fixed(28.0),
        Padding::from([0.0, SP2]),
        Some(on_press),
        (
            Color::TRANSPARENT,
            if selected {
                Color::TRANSPARENT
            } else {
                look.hover
            },
        ),
        radius,
        Color::TRANSPARENT,
    );
    if selected {
        underlined(look, radius, tab)
    } else {
        container(tab)
            .padding(Padding {
                bottom: 2.0,
                ..Padding::ZERO
            })
            .into()
    }
}

/// An open request's tab: rounded on top; the open one is the pane's colour with an accent line.
pub fn request_tab<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    let radius = Radius {
        top_left: R_TILE,
        top_right: R_TILE,
        bottom_left: 0.0,
        bottom_right: 0.0,
    };
    let tab = face(
        content,
        Length::Fixed(31.0),
        Padding::from([0.0, 10.0]),
        Some(on_press),
        (
            Color::TRANSPARENT,
            if selected {
                Color::TRANSPARENT
            } else {
                look.hover
            },
        ),
        radius,
        Color::TRANSPARENT,
    );
    if selected {
        underlined(look, radius, tab)
    } else {
        container(tab)
            .padding(Padding {
                bottom: 2.0,
                ..Padding::ZERO
            })
            .into()
    }
}

/// A row of small chips in one soft track; the chosen one is filled with the accent.
pub fn chips<'a, M: Clone + 'a>(look: &Look, items: Vec<(String, bool, M)>) -> Element<'a, M> {
    let mut track = row![].spacing(SP_H);
    for (label, on, message) in items {
        let ink = if on { look.p.on_accent } else { look.p.text2 };
        track = track.push(face(
            line(look, Role::Secondary, Ink::Text, label).color(ink),
            Length::Fixed(24.0),
            Padding::from([0.0, 10.0]),
            Some(message),
            (
                if on {
                    look.p.accent
                } else {
                    Color::TRANSPARENT
                },
                if on { look.p.accent } else { look.hover },
            ),
            Radius::from(R_PILL),
            Color::TRANSPARENT,
        ));
    }
    fill(alpha(look.p.text, 6.0), R_PILL, track)
        .padding(2)
        .into()
}

/// A radio button with its label.
pub fn radio<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    on: bool,
    on_press: M,
) -> Element<'a, M> {
    let ring = if on { look.p.accent } else { look.line_strong };
    let width = if on { 4.0 } else { 1.5 };
    let dot = container(Space::new())
        .width(Length::Fixed(12.0))
        .height(Length::Fixed(12.0))
        .style(move |_| container::Style {
            border: Border {
                color: ring,
                width,
                radius: R_PILL.into(),
            },
            ..container::Style::default()
        });
    let ink = if on { look.p.text } else { look.p.text2 };
    face(
        row![
            dot,
            line(look, Role::Secondary, Ink::Text, label.into()).color(ink)
        ]
        .spacing(6)
        .align_y(Vertical::Center),
        Length::Fixed(22.0),
        Padding::ZERO,
        Some(on_press),
        (Color::TRANSPARENT, Color::TRANSPARENT),
        Radius::from(R_BADGE),
        Color::TRANSPARENT,
    )
    .into()
}

/// A row of the collections tree or a list: round, soft accent when selected.
pub fn tree_row<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    selected: bool,
    indent: f32,
    on_press: M,
) -> Element<'a, M> {
    face(
        content,
        Length::Fixed(28.0),
        Padding {
            top: 0.0,
            bottom: 0.0,
            left: indent,
            right: SP2,
        },
        Some(on_press),
        (
            if selected {
                look.accent_soft
            } else {
                Color::TRANSPARENT
            },
            if selected {
                look.accent_soft
            } else {
                look.hover
            },
        ),
        Radius::from(R_TILE),
        Color::TRANSPARENT,
    )
    .width(Length::Fill)
    .into()
}

/// A status in its own soft pill.
pub fn status_pill<'a, M: 'a>(look: &Look, color: Hue, text: impl Into<String>) -> Element<'a, M> {
    let ink = hue(look, color);
    fill(
        alpha(ink, 14.0),
        R_PILL,
        line(look, Role::MonoSm, Ink::Text, text.into()).color(ink),
    )
    .height(Length::Fixed(22.0))
    .padding(Padding::from([0.0, 10.0]))
    .align_y(Vertical::Center)
    .into()
}

/// A timing bar: `length` of the track starting at `start`, both as parts of one thousand.
pub fn span_bar<'a, M: 'a>(look: &Look, start: u16, length: u16) -> Element<'a, M> {
    let color = alpha(look.p.text, 40.0);
    let mut track = row![].height(Length::Fixed(6.0));
    if start > 0 {
        track = track.push(Space::new().width(Length::FillPortion(start)));
    }
    track = track.push(
        fill(color, 3.0, Space::new())
            .width(Length::FillPortion(length.max(1)))
            .height(Length::Fill),
    );
    let rest = 1000_u16.saturating_sub(start).saturating_sub(length);
    if rest > 0 {
        track = track.push(Space::new().width(Length::FillPortion(rest)));
    }
    track.width(Length::Fill).into()
}

/// A one line row that scrolls sideways, without a visible bar, when it does not fit.
pub fn strip<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    use iced::widget::scrollable;
    scrollable(content)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        ))
        .width(Length::Fill)
        .into()
}

/// A row of a list or table, as high as a [`ruled`] one; the space parts it from the next.
pub fn spaced<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    iced::widget::column![content.into(), Space::new().height(Length::Fixed(1.0))].into()
}

/// A one pixel line under `content`, for the heads of tables and sub bars.
pub fn ruled<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    iced::widget::column![content.into(), super::card::seam(look)].into()
}

/// A part of a whole as parts of one thousand, for [`span_bar`].
pub fn parts_of_thousand(part: f64) -> u16 {
    let scaled = (part.clamp(0.0, 1.0) * 1000.0).round();
    (0..=1000_u16)
        .find(|value| f64::from(*value) >= scaled)
        .unwrap_or(1000)
}

/// One line that takes the width it is given; a longer one ends in "…" and shows whole in a tooltip.
pub fn elided<'a, M: 'a>(
    look: &Look,
    role: Role,
    ink: Ink,
    font: Option<iced::Font>,
    content: impl Into<String>,
) -> Element<'a, M> {
    let look = *look;
    let content = content.into();
    iced::widget::responsive(move |size| {
        let shown = super::typo::fit_width(&content, size.width, role, font);
        let cut = shown != content;
        let mut text = line(&look, role, ink, shown);
        if let Some(font) = font {
            text = text.font(font);
        }
        if cut {
            super::button::tip_on(&look, text, content.clone())
        } else {
            text.into()
        }
    })
    .width(Length::Fill)
    .height(Length::Fixed(role.metrics().1))
    .into()
}

/// One line of a response comparison, tinted when it was added or removed.
pub fn diff_line<'a, M: 'a>(look: &Look, tint: Option<Hue>, text: String) -> Element<'a, M> {
    let ink = if tint.is_some() {
        super::Ink::Text
    } else {
        super::Ink::Text2
    };
    let words = container(
        super::tc(look, Role::MonoSm, ink, text)
            .font(super::fonts::mono())
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .width(Length::Fill)
    .padding([1.0, super::tokens::SP3]);
    match tint {
        Some(tint) => {
            let color = iced::Color {
                a: 0.14,
                ..hue(look, tint)
            };
            fill(color, 0.0, words).width(Length::Fill).into()
        }
        None => words.into(),
    }
}

/// A line of the response body, tinted when it holds what is searched for.
pub fn matched<'a, M: 'a>(look: &Look, found: bool, content: Element<'a, M>) -> Element<'a, M> {
    if !found {
        return content;
    }
    let color = iced::Color {
        a: 0.18,
        ..hue(look, Hue::Amber)
    };
    fill(color, 0.0, content).width(Length::Fill).into()
}

/// A tree row that can be dragged: it reports the press and the release instead of a click.
pub fn drag_row<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    selected: bool,
    hovered: bool,
    indent: f32,
    on_press: M,
    on_release: M,
) -> Element<'a, M> {
    let color = if selected {
        look.accent_soft
    } else if hovered {
        look.hover
    } else {
        Color::TRANSPARENT
    };
    let face = fill(color, R_TILE, content)
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: indent,
            right: SP2,
        })
        .align_y(Vertical::Center);
    let (pressed, released) = (on_press.clone(), on_release.clone());
    let area = iced::widget::mouse_area(face)
        .on_press(on_press)
        .on_release(on_release)
        .interaction(iced::mouse::Interaction::Pointer);
    super::focus::stop(area)
        .kind(super::focus::Kind::Row)
        .radius(R_TILE)
        .press(move || vec![pressed.clone(), released.clone()])
        .into()
}

/// Scrolls a wide table both ways.
pub fn scroll_both<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollable, Scrollbar};
    let look = *look;
    let bar = Scrollbar::new().width(6).scroller_width(6).spacing(4);
    Scrollable::new(content)
        .direction(Direction::Both {
            vertical: bar,
            horizontal: bar,
        })
        .style(move |theme, status| super::layout::scroll_style(&look, theme, status))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// [`scroll_both`] that reports how far down it is, for bodies that build only the lines in view.
pub fn scroll_both_watched<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    on_scroll: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollable, Scrollbar};
    let look = *look;
    let bar = Scrollbar::new().width(6).scroller_width(6).spacing(4);
    Scrollable::new(content)
        .direction(Direction::Both {
            vertical: bar,
            horizontal: bar,
        })
        .on_scroll(move |viewport| on_scroll(viewport.absolute_offset().y))
        .style(move |theme, status| super::layout::scroll_style(&look, theme, status))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
