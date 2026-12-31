//! The terminal pane: its tab, its header and its terminal stand on one ground.

use super::look::{alpha, Ink, Look};
use super::shade::{shade, Tones};
use super::tokens::*;
use super::typo::{line, Role};
use crate::frame::model::State;
use iced::border::Radius;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The pane header's height.
pub const PANE_HEADER: f32 = 36.0;
/// A quiet pane's header height, corner and the room round its terminal.
pub const QUIET_HEADER: f32 = 44.0;
const R_QUIET: f32 = 14.0;
pub const QUIET_MARGIN: f32 = 6.0;
/// The height of an agent pane's footer.
pub const PANE_FOOT: f32 = 28.0;

/// The state pill's height.
const STATE_HEIGHT: f32 = 22.0;
/// The state pill's side padding.
pub const STATE_PAD: f32 = 8.0;

/// The branch link's side padding.
const BRANCH_PAD: f32 = 6.0;

/// Between the disc, the name and the chevron of a session's account.
const ACCOUNT_GAP: f32 = 6.0;
/// The disc's side, and its gap to the button's round end, the same as above and under it.
const ACCOUNT_DISC: f32 = 16.0;
const ACCOUNT_EDGE: f32 = (STATE_HEIGHT - ACCOUNT_DISC) / 2.0;

/// What a pane's outline says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ring {
    /// Nothing: the pane is the only one, and its tab runs into it.
    None,
    /// One of several panes.
    Rest,
    /// The pane being worked in.
    Focused,
    /// The session waits for the person.
    Waits,
}

/// A pane's outline and its two upper corners, each square where the open tab runs into it.
#[derive(Debug, Clone, Copy)]
pub struct Edge {
    pub ring: Ring,
    pub joined: (bool, bool),
}

impl Edge {
    /// The line round a pane on a theme that looks like a thing. On Chalkboard it is chalked over the pane.
    fn penned(self, look: &Look, round: f32) -> Border {
        use super::paper::Stuff;
        let sheet = look.outlined(round);
        let color = self.pen(look);
        if look.news() && self.ring != Ring::Rest {
            return look.headed_edge(color);
        }
        let width = match look.stuff {
            Some(Stuff::Slate) => 0.0,
            Some(Stuff::Cork) if color == sheet.color => 0.0,
            Some(Stuff::Cork) => 1.5,
            _ => sheet.width,
        };
        let part = |joined: bool, radius: f32| if joined { 0.0 } else { radius };
        Border {
            color,
            width,
            radius: Radius {
                top_left: part(self.joined.0, sheet.radius.top_left),
                top_right: part(self.joined.1, sheet.radius.top_right),
                ..sheet.radius
            },
        }
    }

    fn pen(self, look: &Look) -> Color {
        match self.ring {
            Ring::Focused => look.accent_ink,
            Ring::Waits => look.needs_ink,
            Ring::None | Ring::Rest => look.edge().0,
        }
    }

    fn face(self, look: &Look, round: f32) -> Radius {
        if look.paper() {
            return self.penned(look, round).radius;
        }
        self.radius(round)
    }

    fn radius(self, round: f32) -> Radius {
        Radius {
            top_left: if self.joined.0 { 0.0 } else { round },
            top_right: if self.joined.1 { 0.0 } else { round },
            ..Radius::new(round)
        }
    }

    fn border(self, look: &Look, round: f32) -> Border {
        if look.paper() {
            return self.penned(look, round);
        }
        let color = match self.ring {
            Ring::None if super::focus::high_contrast() => look.ring,
            Ring::None => Color::TRANSPARENT,
            Ring::Rest => look.ring,
            Ring::Focused => look.pane_ring,
            Ring::Waits => look.needs_ring,
        };
        Border {
            color,
            width: if color.a > 0.0 { 1.0 } else { 0.0 },
            radius: self.radius(round),
        }
    }
}

/// `over` painted on `under`, as one colour.
fn laid(over: Color, under: Color) -> Color {
    let rest = under.a * (1.0 - over.a);
    let a = over.a + rest;
    if a <= 0.0 {
        return Color::TRANSPARENT;
    }
    let part = |o: f32, u: f32| (o * over.a + u * rest) / a;
    Color {
        r: part(over.r, under.r),
        g: part(over.g, under.g),
        b: part(over.b, under.b),
        a,
    }
}

/// The one ground under a pane's tab, header and terminal. `dim` is the dim in percent when a background picture shows
/// behind the panes, which then let some of it through.
pub fn ground(look: &Look, quiet: bool, dim: Option<u8>) -> Color {
    let veil = alpha(look.p.surface, 55.0);
    match (quiet, dim) {
        (true, None) => look.p.surface,
        (true, Some(_)) => veil,
        (false, None) => look.p.well,
        (false, Some(dim)) => laid(alpha(look.p.terminal.background, f32::from(dim)), veil),
    }
}

/// The pane title, never wrapping; the pane being worked in has the stronger ink.
pub fn pane_title<'a>(
    look: &Look,
    focused: bool,
    title: impl Into<String>,
) -> iced::widget::Text<'a> {
    let ink = if focused { Ink::Text } else { Ink::Text2 };
    line(look, Role::Name, ink, title.into())
}

/// A pane header, on the pane's own ground: `lead` items (mark, title, chips), flexible space, then `trailing` buttons.
/// The caller makes it pressable. A quiet pane's is taller.
pub fn pane_header<'a, M: Clone + 'a>(
    quiet: bool,
    lead: Vec<Element<'a, M>>,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut bar = row![].spacing(SP2).align_y(iced::Alignment::Center);
    for item in lead {
        bar = bar.push(item);
    }
    bar = bar.push(Space::new().width(Length::Fill));
    for item in trailing {
        bar = bar.push(item);
    }
    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(if quiet {
            QUIET_HEADER
        } else {
            PANE_HEADER
        }))
        .align_y(iced::alignment::Vertical::Center)
        .padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 0.0,
            left: SP3,
        })
        .into()
}

/// A pane's tab: the one in front sits on a soft fill.
pub fn tab_face<'a, M: 'a>(
    look: &Look,
    active: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let ground = look.tab_fill;
    container(content)
        .height(Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .padding(Padding::from([0.0, SP2]))
        .style(move |_| container::Style {
            background: active.then_some(Background::Color(ground)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A quiet pane's frame: round, with a ring only where it says something. The terminal sits inside it on its own round
/// ground.
pub fn quiet_frame<'a, M: 'a>(
    look: &Look,
    edge: Edge,
    content: Element<'a, M>,
    size: (f32, f32),
    dim: Option<u8>,
) -> Element<'a, M> {
    let look = *look;
    let fill = ground(&look, true, dim);
    let ring = match edge.ring {
        Ring::Rest => Ring::None,
        ring => ring,
    };
    let edge = Edge { ring, ..edge };
    let framed = container(content)
        .width(Length::Fixed(size.0))
        .height(Length::Fixed(size.1))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            text_color: Some(look.p.term_fg),
            border: edge.border(&look, R_QUIET),
            shadow: look.pinned(),
            ..container::Style::default()
        })
        .into();
    super::paper::chalked(&look, framed, edge.pen(&look), edge.radius(R_QUIET))
}

/// The terminal's ground inside a quiet pane.
pub fn quiet_body<'a, M: 'a>(look: &Look, body: Element<'a, M>, dim: Option<u8>) -> Element<'a, M> {
    // On Notebook the rows are ruled on the sheet itself.
    let ground = if look.paper() {
        look.p.surface
    } else {
        look.p.terminal.background
    };
    let ground = dim.map_or(ground, |dim| alpha(ground, f32::from(dim)));
    let face = container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(ground)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    container(face)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: QUIET_MARGIN,
            bottom: QUIET_MARGIN,
            left: QUIET_MARGIN,
        })
        .into()
}

/// A box floating inside a quiet pane.
pub fn floating<'a, M: 'a>(look: &Look, content: Element<'a, M>) -> Element<'a, M> {
    let look = *look;
    iced::widget::opaque(
        container(content)
            .padding(SP1)
            .width(Length::Fill)
            .style(move |_| super::card::overlay_style(&look, R_QUIET)),
    )
}

/// The branch in a pane header: plain text with its icon, filled only under the pointer.
/// `on_press` is `None` while there is nothing to open.
pub fn branch_link<'a, M: Clone + 'a>(
    look: &Look,
    words: impl Into<String>,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let content = row![
        super::icon_sized(super::icons::BRANCH, ICON_SM, look.p.text3),
        slanted_words(words.into()),
    ]
    .spacing(SP1)
    .align_y(iced::Alignment::Center);
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center),
    )
    .height(Length::Fixed(STATE_HEIGHT))
    .padding(Padding::from([0.0, BRANCH_PAD]))
    .on_press_maybe(on_press)
    .style(move |_, status| {
        let lit = matches!(
            status,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
        );
        iced::widget::button::Style {
            background: lit.then_some(Background::Color(look.hover)),
            text_color: if lit { look.p.text } else { look.p.text3 },
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}

/// The account a session runs on, as a control: its disc as on the top bar, its name when there is room and a chevron,
/// which say that a press opens a list. `wrong` is for a sign-in that needs the person.
pub fn account_button<'a, M: Clone + 'a>(
    look: &Look,
    (initials, tint): (String, Color),
    words: Option<String>,
    wrong: bool,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let (fill, ink, tint) = if wrong {
        (look.needs_soft, look.needs_ink, look.p.needs)
    } else {
        (look.fill_neutral, look.p.text2, tint)
    };
    let disc = super::account_disc(&look, initials, tint, ACCOUNT_DISC);
    let mut content = row![disc]
        .spacing(ACCOUNT_GAP)
        .align_y(iced::Alignment::Center);
    if let Some(words) = words {
        content = content.push(super::typo::plain(Role::Secondary, words));
    }
    let chevron = if wrong { ink } else { look.p.text3 };
    content = content.push(super::icon_sized(
        super::icons::CHEVRON_DOWN,
        ICON_SM,
        chevron,
    ));
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center),
    )
    .height(Length::Fixed(STATE_HEIGHT))
    .padding(Padding::from([0.0, STATE_PAD]).left(ACCOUNT_EDGE))
    .on_press(on_press)
    .style(move |_, status| {
        use iced::widget::button::Status;
        let share = match status {
            Status::Pressed => 18.0,
            Status::Hovered => 14.0,
            _ if open => 14.0,
            _ => 0.0,
        };
        let lit = share > 0.0;
        let ground = match (lit, wrong) {
            (false, _) => fill,
            (true, true) => super::look::mix(ink, fill, share),
            (true, false) => alpha(look.p.text, share),
        };
        iced::widget::button::Style {
            background: Some(Background::Color(ground)),
            text_color: if lit && !wrong { look.p.text } else { ink },
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}

/// The width of [`account_button`] around `words`.
pub fn account_width(words: Option<&str>) -> f32 {
    let words = words.map_or(0.0, |words| {
        super::typo::text_width(words, Role::Secondary, None) + ACCOUNT_GAP
    });
    ACCOUNT_EDGE + ACCOUNT_DISC + ACCOUNT_GAP + words + ICON_SM + STATE_PAD
}

/// Quiet words of a pane's header, slanted on Front page.
fn slanted_words<'a>(words: String) -> iced::widget::Text<'a> {
    let font = super::fonts::slanted_for(&words);
    let words = super::typo::plain(Role::Secondary, words);
    match font {
        Some(font) => words.font(font),
        None => words,
    }
}

/// The width of [`branch_link`] around `words`.
pub fn branch_width(words: &str) -> f32 {
    super::typo::text_width(words, Role::Secondary, None) + ICON_SM + SP1 + 2.0 * BRANCH_PAD
}

/// A session's state where there is no room for its word: the coloured dot, the word in a tooltip. `of` is the
/// session, whose change of colour eases; without one the dot takes its colour at once.
pub fn state_dot<'a, M: 'a>(look: &Look, state: State, of: Option<u64>) -> Element<'a, M> {
    let color = state_color(look, state);
    let tones = Tones {
        ink: color,
        fill: color,
    };
    let dot = Space::new()
        .width(Length::Fixed(8.0))
        .height(Length::Fixed(8.0));
    let dot = eased(dot, of, tones, 0.0);
    super::tip_on(look, dot, state.label())
}

/// `content` in `tones` on a pill, easing to them when `of` says whose state it is.
fn eased<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    of: Option<u64>,
    tones: Tones,
    ring: f32,
) -> Element<'a, M> {
    match of {
        Some(of) => shade(content, of, tones, R_PILL, ring),
        None => container(content)
            .style(move |_| container::Style {
                text_color: Some(tones.ink),
                background: Some(Background::Color(tones.fill)),
                border: Border {
                    color: tones.ink,
                    width: ring,
                    radius: R_PILL.into(),
                },
                ..container::Style::default()
            })
            .into(),
    }
}

fn state_color(look: &Look, state: State) -> Color {
    match state {
        State::Needs => look.p.needs,
        State::Working => look.p.working,
        State::Done => look.p.done,
        State::Exited => look.p.err,
        State::Idle => look.p.text3,
    }
}

/// A session's state: a dot (a ring while idle) and its word. Without the word it is a tinted pill that says it in a
/// tooltip.
pub fn state_mark<'a, M: 'a>(
    look: &Look,
    state: State,
    worded: bool,
    of: Option<u64>,
) -> Element<'a, M> {
    let color = state_color(look, state);
    let hollow = state == State::Idle;
    let word = worded.then(|| state.label());
    let dot = Tones {
        ink: color,
        fill: if hollow {
            Color { a: 0.0, ..color }
        } else {
            color
        },
    };
    let space = Space::new()
        .width(Length::Fixed(8.0))
        .height(Length::Fixed(8.0));
    let fill = if worded {
        Color { a: 0.0, ..color }
    } else if hollow {
        alpha(look.p.text, 7.0)
    } else {
        alpha(color, 14.0)
    };
    let mut content = row![eased(space, of, dot, 1.5)]
        .spacing(SP1 + 2.0)
        .align_y(iced::Alignment::Center);
    if let Some(word) = word {
        content = content.push(line(look, Role::Secondary, Ink::Text2, word));
    }
    let pill = container(content)
        .height(Length::Fixed(STATE_HEIGHT))
        .padding(Padding::from([0.0, STATE_PAD]))
        .align_y(iced::alignment::Vertical::Center);
    let tones = Tones {
        ink: look.p.text2,
        fill,
    };
    let pill = eased(pill, of, tones, 0.0);
    match word {
        None => super::tip_on(look, pill, state.label()),
        Some(_) => pill,
    }
}

/// The pane frame: header over body on one ground, with its outline over both.
pub fn pane_frame<'a, M: 'a>(
    look: &Look,
    edge: Edge,
    header: Element<'a, M>,
    body: Element<'a, M>,
    size: (f32, f32),
    dim: Option<u8>,
) -> Element<'a, M> {
    let look = *look;
    let fill = ground(&look, false, dim);
    let header = super::paper::pane_head(&look, header);
    let face = container(column![header, body])
        .width(Length::Fixed(size.0))
        .height(Length::Fixed(size.1))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            text_color: Some(look.p.term_fg),
            border: Border {
                radius: edge.face(&look, R_CARD),
                ..Border::default()
            },
            shadow: look.pinned(),
            ..container::Style::default()
        });
    // The outline lies over the body, which would otherwise paint it out.
    let ring = container(Space::new())
        .width(Length::Fixed(size.0))
        .height(Length::Fixed(size.1))
        .style(move |_| container::Style {
            border: edge.border(&look, R_CARD),
            ..container::Style::default()
        });
    let framed = iced::widget::stack![face, ring].into();
    super::paper::chalked(&look, framed, edge.pen(&look), edge.radius(R_CARD))
}
