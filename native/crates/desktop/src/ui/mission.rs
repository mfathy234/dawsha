//! The parts of the Missions board: the row of missions, the dark head of the one shown, its task cards and the panel of the
//! chosen task.

use super::look::{alpha, mix, Look};
use super::tokens::*;
use super::typo::Role;
use super::{fonts, Ink};
use iced::alignment::Vertical;
use iced::widget::text::LineHeight;
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Background, Border, Color, Element, Length, Padding, Pixels};

/// The width of the names beside the task's facts.
const FACT_NAME: f32 = 110.0;
/// The most lines a title takes on a narrow board.
const TITLE_LINES: u8 = 3;

/// A title that starts with right-to-left text still lays out from the left.
pub fn ltr(words: &str) -> String {
    format!("\u{200E}{words}")
}

fn words<'a>(
    content: impl Into<String>,
    size: f32,
    line: f32,
    color: Color,
    strong: bool,
) -> iced::widget::Text<'a> {
    text(content.into())
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(if strong {
            fonts::ui_semi()
        } else {
            fonts::ui()
        })
        .color(color)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// A choice in a row of choices; the chosen one is tinted.
    Choice(bool),
    /// A quiet round button on the panel.
    Quiet,
    /// A quiet button on the dark head.
    OnDark,
}

/// A round button that is not the page's main action.
pub fn round<'a, M: Clone + 'a>(
    look: &Look,
    kind: Press,
    label: impl Into<String>,
    message: M,
    fill: bool,
) -> Element<'a, M> {
    let look = *look;
    let face = container(
        text(label.into())
            .size(FS2)
            .line_height(LineHeight::Absolute(Pixels(18.0)))
            .font(fonts::ui()),
    )
    .padding(Padding::from([7.0, 14.0]));
    let face = if fill {
        face.center_x(Length::Fill)
    } else {
        face
    };
    super::press::press(face)
        .padding(0)
        .width(if fill { Length::Fill } else { Length::Shrink })
        .on_press(message)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let (ground, ink, edge) = match kind {
                Press::Choice(true) => (look.accent_soft, look.accent_ink, Color::TRANSPARENT),
                Press::Choice(false) => (look.p.well, look.p.text, look.seam),
                Press::Quiet => (look.p.well, look.p.text, look.seam),
                Press::OnDark => (look.anchor_fill, look.anchor_ink, look.anchor_line),
            };
            let ground = match kind {
                Press::Choice(false) if !hovered => Color::TRANSPARENT,
                _ => ground,
            };
            button::Style {
                background: Some(Background::Color(ground)),
                text_color: ink,
                border: Border {
                    color: if hovered && kind != Press::Choice(true) {
                        look.accent_ink
                    } else {
                        edge
                    },
                    width: 1.0,
                    radius: R_PILL.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

/// A row of buttons that goes on to the next line when it is full.
pub fn wrapped<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Element<'a, M> {
    row(items)
        .spacing(10)
        .align_y(Vertical::Center)
        .wrap()
        .vertical_spacing(10)
        .into()
}

/// The dark head of a mission: its title and actions, its state line and a bar for each milestone.
pub fn head<'a, M: 'a>(
    look: &Look,
    title: &str,
    actions: Vec<Element<'a, M>>,
    meta: Element<'a, M>,
    bars: Vec<Element<'a, M>>,
    compact: bool,
) -> Element<'a, M> {
    let name = if compact {
        clamped(look, title, look.anchor_ink)
    } else {
        words(ltr(title), 24.0, 29.0, look.anchor_ink, true)
            .width(Length::Fill)
            .into()
    };
    // In a narrow column the buttons would squeeze the title to a few letters, so they take a line of their own.
    let below = compact && actions.len() > 1;
    let mut top = row![name].spacing(SP2);
    let mut buttons = Vec::new();
    for action in actions {
        if below {
            buttons.push(action);
        } else {
            top = top.push(action);
        }
    }
    let mut content = column![top, Space::new().height(6.0), meta].spacing(SP1);
    if below {
        content = content
            .push(Space::new().height(SP2))
            .push(row(buttons).spacing(SP2).wrap().vertical_spacing(SP2));
    }
    content = content
        .push(Space::new().height(18.0))
        .push(row(bars).spacing(SP3));
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([18.0, SP5]))
        .style(move |_| super::card::anchor_style(&look))
        .into()
}

/// The rest of the state line on the dark head.
pub fn head_words<'a, M: 'a>(look: &Look, content: impl Into<String>) -> Element<'a, M> {
    words(content, FS2, 20.0, look.anchor_muted, false).into()
}

/// One milestone's bar with its name under it.
pub fn milestone_bar<'a, M: 'a>(
    look: &Look,
    name: &str,
    parts: Vec<super::bar::Part>,
    total: usize,
) -> Element<'a, M> {
    column![
        super::bar::split_bar(parts, total),
        words(ltr(name), FS1, 16.0, look.anchor_muted, false)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
    ]
    .spacing(6)
    .width(Length::FillPortion(1))
    .into()
}

/// A mission or task state as a word in a soft pill. `state` is the key the released app colours by.
pub fn state<'a, M: 'a>(
    look: &Look,
    label: impl Into<String>,
    state: &str,
    on_dark: bool,
) -> Element<'a, M> {
    let soft = alpha(look.p.text, 8.0);
    let (ground, ink) = match state {
        "running" | "done" | "complete" => (look.accent_soft, look.accent_ink),
        "work" | "review" => (look.accent_soft, look.p.working),
        "draft" | "paused" => (look.needs_soft, look.needs_ink),
        "failed" | "interrupted" => (mix(look.p.err, look.p.surface, 14.0), look.p.err),
        "queued" => (soft, look.p.text2),
        _ => (soft, look.p.text2),
    };
    let (ground, ink) = if on_dark {
        (look.anchor_fill, look.anchor_ink)
    } else {
        (ground, ink)
    };
    container(words(label, FS2, FS2, ink, false))
        .height(Length::Fixed(22.0))
        .padding(Padding::from([0.0, 10.0]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(ground)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// What the person should do next, on a tint: amber, or red when a task failed.
pub fn next<'a, M: 'a>(
    look: &Look,
    title: &'static str,
    body: impl Into<String>,
    bad: bool,
) -> Element<'a, M> {
    let ground = if bad {
        mix(look.p.err, look.p.surface, 11.0)
    } else {
        mix(look.p.needs, look.p.surface, 10.0)
    };
    let content = column![
        super::typo::t(look, Role::Label, title),
        super::typo::tc(look, Role::Body, Ink::Text2, body.into())
    ];
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([14.0, SP4]))
        .style(move |_| container::Style {
            background: Some(Background::Color(ground)),
            border: Border {
                radius: R_CARD.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A milestone's heading over its tasks, with their count and time at the end.
pub fn group<'a, M: 'a>(look: &Look, name: &str, meta: String) -> Element<'a, M> {
    container(
        row![
            words(ltr(name), 15.0, 20.0, look.p.text, true).width(Length::Fill),
            words(meta, FS2, 20.0, look.p.text3, false)
        ]
        .spacing(SP3),
    )
    .padding(Padding {
        top: 14.0,
        right: SP1,
        bottom: 0.0,
        left: SP1,
    })
    .into()
}

/// A task in the board's list.
pub fn task<'a, M: Clone + 'a>(
    look: &Look,
    title: &str,
    pill: Element<'a, M>,
    meta: Vec<String>,
    selected: bool,
    message: M,
) -> Element<'a, M> {
    let look_of = *look;
    let mut facts: Vec<Element<'a, M>> = Vec::new();
    for item in meta {
        facts.push(words(item, FS1, 16.0, look.p.text3, false).into());
    }
    let content = column![
        row![
            words(ltr(title), FS2, 18.0, look.p.text, false)
                .font(fonts::ui_medium())
                .width(Length::Fill),
            pill
        ]
        .spacing(SP4),
        row(facts).spacing(14).wrap().vertical_spacing(SP1)
    ]
    .spacing(SP1);
    let card = super::press::press(content)
        .width(Length::Fill)
        .padding(Padding::from([SP3, 14.0]))
        .on_press(message)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(look_of.p.surface)),
            text_color: look_of.p.text,
            border: Border {
                color: if selected {
                    look_of.focus
                } else if status == button::Status::Hovered {
                    look_of.line_strong
                } else {
                    look_of.line
                },
                width: 1.0,
                radius: R_TILE.into(),
            },
            ..button::Style::default()
        });
    container(card)
        .padding(3)
        .style(move |_| container::Style {
            border: Border {
                color: if selected {
                    look_of.accent_soft
                } else {
                    Color::TRANSPARENT
                },
                width: 3.0,
                radius: (R_TILE + 3.0).into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The panel of the chosen task, scrolling inside itself.
pub fn panel<'a, M: 'a>(
    look: &Look,
    id: &'static str,
    content: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let look_of = *look;
    let inner = container(column(content).spacing(14))
        .width(Length::Fill)
        .padding(SP5);
    container(super::scroll_named(look, id, inner))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(move |_| container::Style {
            background: Some(Background::Color(look_of.p.surface)),
            border: Border {
                color: look_of.line,
                width: 1.0,
                radius: R_CARD.into(),
            },
            shadow: super::card::card_style(&look_of).shadow,
            ..container::Style::default()
        })
        .into()
}

/// The title of the panel.
pub fn title<'a, M: 'a>(look: &Look, content: &str, compact: bool) -> Element<'a, M> {
    if compact {
        return clamped(look, content, look.p.text);
    }
    words(ltr(content), 18.0, 24.0, look.p.text, true)
        .width(Length::Fill)
        .into()
}

/// A title at section size on at most three lines; the whole of a longer one is in its tooltip.
fn clamped<'a, M: 'a>(look: &Look, content: &str, color: Color) -> Element<'a, M> {
    let look = *look;
    let content = content.to_string();
    iced::widget::responsive(move |size| {
        let shown = super::clamp_lines(&content, Role::SectionTitle, size.width, TITLE_LINES);
        let cut = shown.ends_with('…');
        let words = super::typo::t(&look, Role::SectionTitle, ltr(&shown))
            .color(color)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(Length::Fill);
        if cut {
            super::tip_on(&look, words, content.clone())
        } else {
            words.into()
        }
    })
    .width(Length::Fill)
    .height(Length::Shrink)
    .into()
}

/// A small heading inside the panel.
pub fn part<'a, M: 'a>(look: &Look, content: impl Into<String>) -> Element<'a, M> {
    container(words(content, FS2, 20.0, look.p.text2, false).font(fonts::ui_medium()))
        .padding(Padding {
            top: SP1,
            ..Padding::ZERO
        })
        .into()
}

/// A name and its value in the panel's facts.
pub fn fact<'a, M: 'a>(look: &Look, name: &'static str, value: Element<'a, M>) -> Element<'a, M> {
    row![
        words(name, FS2, 20.0, look.p.text3, false).width(Length::Fixed(FACT_NAME)),
        container(value).width(Length::Fill)
    ]
    .spacing(SP3)
    .into()
}

/// A file path or task id on a round tint; with a message it goes there.
pub fn tag<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<String>,
    message: Option<M>,
) -> Element<'a, M> {
    let look_of = *look;
    let face = text(content.into())
        .size(FS1)
        .line_height(LineHeight::Absolute(Pixels(18.0)))
        .font(fonts::mono())
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
    super::press::press(face)
        .padding(Padding::from([3.0, 10.0]))
        .on_press_maybe(message)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(look_of.p.raised)),
            text_color: look_of.p.text2,
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .into()
}

/// When a worker started a task, on the accent's tint.
pub fn start<'a, M: 'a>(look: &Look, content: impl Into<String>) -> Element<'a, M> {
    let ground = alpha(look.accent_ink, 9.0);
    container(
        text(content.into())
            .size(FS1)
            .line_height(LineHeight::Absolute(Pixels(18.0)))
            .font(fonts::mono())
            .color(look.accent_ink),
    )
    .padding(Padding::from([5.0, 9.0]))
    .style(move |_| container::Style {
        background: Some(Background::Color(ground)),
        border: Border {
            radius: R_CONTROL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// A line that opens and closes what is under it.
pub fn summary<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<String>,
    open: bool,
    message: M,
) -> Element<'a, M> {
    let icon = if open {
        super::icons::CHEVRON_DOWN
    } else {
        super::icons::CHEVRON_RIGHT
    };
    let face = row![
        super::icon_sized(icon, ICON_SM, look.p.text2),
        words(content, FS2, 20.0, look.p.text2, false).width(Length::Fill)
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    super::press::press(face)
        .width(Length::Fill)
        .padding(0)
        .on_press(message)
        .style(|_, _| button::Style::default())
        .into()
}

/// Program output or a patch, as written, in a well that scrolls both ways.
pub fn output<'a, M: 'a>(look: &Look, content: impl Into<String>) -> Element<'a, M> {
    let look_of = *look;
    let body = container(
        text(content.into())
            .size(FS1)
            .line_height(LineHeight::Absolute(Pixels(18.0)))
            .font(fonts::mono())
            .wrapping(iced::widget::text::Wrapping::None)
            .color(look.p.text2),
    )
    .padding(Padding::from([SP2, 10.0]));
    container(
        scrollable(body)
            .direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::new().width(6).scroller_width(6),
                horizontal: scrollable::Scrollbar::new().width(6).scroller_width(6),
            })
            .style(move |theme, status| super::layout::scroll_style(&look_of, theme, status)),
    )
    .width(Length::Fill)
    .max_height(280.0)
    .style(move |_| container::Style {
        background: Some(Background::Color(look_of.p.well)),
        border: Border {
            radius: R_CONTROL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// A dated line with a seam under it.
pub fn entry<'a, M: 'a>(look: &Look, lines: Vec<Element<'a, M>>) -> Element<'a, M> {
    column![
        container(column(lines).spacing(6)).padding(Padding::from([SP3, 0.0])),
        super::card::seam(look)
    ]
    .into()
}
