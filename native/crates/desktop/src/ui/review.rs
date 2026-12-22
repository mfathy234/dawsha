//! The pieces of the pull request review page: diff lines unified and side by side, the file rows, the comment cards
//! and the grey blocks shown while it loads.

use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use dawsha_editor::Span;
use iced::alignment::Vertical;
use iced::widget::text::{LineHeight, Span as TextSpan, Wrapping};
use iced::widget::{container, mouse_area, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding, Pixels};

/// Whether a line was added, removed or left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffMark {
    Same,
    Added,
    Removed,
}

/// What one line of a diff shows.
pub struct Code<'a> {
    pub mark: DiffMark,
    pub text: &'a str,
    pub spans: &'a [Span],
    /// The changed characters, marked in the side-by-side view.
    pub changed: Option<(usize, usize)>,
}

/// The comment button of a changed line: there while `shown`, and the line reports the pointer.
pub struct Comment<M> {
    pub shown: bool,
    pub press: M,
    pub enter: M,
    pub exit: M,
}

const NUMBER: f32 = 38.0;
const GUTTER: f32 = 22.0;
const LINE: f32 = 20.0;
const CODE_SIZE: f32 = 12.5;
/// The width of one character of the code font.
const CELL: f32 = CODE_SIZE * 0.6;
/// A tab's width in cells, as the text shaper draws it.
const TAB: usize = 8;
/// The deepest indent a wrapped line carries on under.
const HANG: usize = 24;

/// How many leading characters of a line are indent, and how many cells they take.
fn indent(text: &str) -> (usize, usize) {
    let mut cells = 0;
    let mut chars = 0;
    for letter in text.chars() {
        let step = match letter {
            ' ' => 1,
            '\t' => TAB,
            _ => break,
        };
        if cells + step > HANG {
            break;
        }
        cells += step;
        chars += 1;
    }
    (chars, cells)
}

fn tint(look: &Look, mark: DiffMark, percent: f32) -> Option<Color> {
    match mark {
        DiffMark::Added => Some(alpha(look.p.accent, percent)),
        DiffMark::Removed => Some(alpha(look.p.err, percent)),
        DiffMark::Same => None,
    }
}

fn filled<'a, M: 'a>(content: impl Into<Element<'a, M>>, fill: Option<Color>) -> Element<'a, M> {
    container(content)
        .width(Length::Fill)
        .height(Length::Shrink)
        .style(move |_| container::Style {
            background: fill.map(Background::Color),
            ..container::Style::default()
        })
        .into()
}

/// The code of a line in its syntax colours, with the changed characters on a stronger tint. Long lines wrap, and carry
/// on under where the line's own indent ends.
fn code<'a, M: 'a>(look: &Look, code: &Code<'_>) -> Element<'a, M> {
    let chars: Vec<char> = code.text.chars().collect();
    let strong = tint(look, code.mark, 28.0);
    let mut cuts = vec![chars.len()];
    cuts.extend(code.spans.iter().flat_map(|span| [span.start, span.end]));
    if let Some((from, to)) = code.changed {
        cuts.extend([from, to]);
    }
    let (skip, cells) = indent(code.text);
    cuts.push(skip);
    cuts.retain(|at| *at >= skip && *at <= chars.len());
    cuts.sort_unstable();
    cuts.dedup();
    let mut runs: Vec<TextSpan<'a, ()>> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let color = code
            .spans
            .iter()
            .find(|span| span.start <= from && to <= span.end)
            .map_or(look.p.text, |span| {
                Color::from_rgb8(span.color[0], span.color[1], span.color[2])
            });
        let mut run = TextSpan::new(chars[from..to].iter().collect::<String>()).color(color);
        let marked = code
            .changed
            .is_some_and(|(start, end)| start <= from && to <= end);
        if let Some(fill) = strong.filter(|_| marked) {
            run = run.background(fill);
        }
        runs.push(run);
    }
    let words = iced::widget::text::Rich::with_spans(runs)
        .size(CODE_SIZE)
        .line_height(LineHeight::Absolute(Pixels(LINE)))
        .font(super::fonts::mono())
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill);
    if cells == 0 {
        return words.into();
    }
    row![
        Space::new().width(Length::Fixed(cells as f32 * CELL)),
        words
    ]
    .width(Length::Fill)
    .into()
}

fn number<'a, M: 'a>(look: &Look, value: Option<u64>) -> Element<'a, M> {
    container(line(
        look,
        Role::MonoSm,
        Ink::Text3,
        value.map(|value| value.to_string()).unwrap_or_default(),
    ))
    .width(Length::Fixed(NUMBER))
    .height(Length::Fixed(LINE))
    .align_x(iced::alignment::Horizontal::Right)
    .align_y(Vertical::Center)
    .into()
}

fn plus<'a, M: Clone + 'a>(look: &Look, comment: Option<&Comment<M>>) -> Element<'a, M> {
    let look = *look;
    let slot: Element<'a, M> = match comment.filter(|comment| comment.shown) {
        Some(comment) => super::press::press(
            container(super::icon_sized(super::icons::PLUS, 12.0, look.p.text))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .padding(0)
        .on_press(comment.press.clone())
        .style(move |_, _| iced::widget::button::Style {
            background: Some(Background::Color(look.hover)),
            border: Border {
                radius: R_MICRO.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        })
        .into(),
        None => Space::new().into(),
    };
    container(slot).center_x(Length::Fixed(GUTTER)).into()
}

fn pointed<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    comment: Option<Comment<M>>,
) -> Element<'a, M> {
    match comment {
        Some(comment) => mouse_area(content)
            .on_enter(comment.enter)
            .on_exit(comment.exit)
            .into(),
        None => content,
    }
}

fn sign(mark: DiffMark) -> &'static str {
    match mark {
        DiffMark::Added => "+",
        DiffMark::Removed => "−",
        DiffMark::Same => "",
    }
}

/// A unified diff line: the button, both line numbers, the sign and the code.
pub fn diff_line<'a, M: Clone + 'a>(
    look: &Look,
    text: Code<'_>,
    old: Option<u64>,
    new: Option<u64>,
    comment: Option<Comment<M>>,
) -> Element<'a, M> {
    let ink = match text.mark {
        DiffMark::Added => Ink::Accent,
        DiffMark::Removed => Ink::Danger,
        DiffMark::Same => Ink::Text3,
    };
    let content = row![
        plus(look, comment.as_ref()),
        number(look, old),
        number(look, new),
        container(line(look, Role::MonoSm, ink, sign(text.mark)))
            .center_x(Length::Fixed(16.0))
            .center_y(Length::Fixed(LINE)),
        code(look, &text),
    ]
    .spacing(SP1)
    .padding(Padding {
        right: SP4,
        ..Padding::ZERO
    });
    pointed(filled(content, tint(look, text.mark, 9.0)), comment)
}

/// One side of a side-by-side row and the tint behind it.
pub struct Half<'a, M> {
    fill: Option<Color>,
    content: Element<'a, M>,
}

/// The button, the line number and the code. An absent side is a faint tint.
pub fn diff_side<'a, M: Clone + 'a>(
    look: &Look,
    side: Option<(Code<'_>, Option<u64>)>,
    comment: Option<Comment<M>>,
) -> Half<'a, M> {
    let Some((text, at)) = side else {
        return Half {
            fill: Some(alpha(look.p.text, 4.0)),
            content: Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(LINE))
                .into(),
        };
    };
    let content = row![
        plus(look, comment.as_ref()),
        number(look, at),
        code(look, &text),
    ]
    .spacing(6)
    .padding(Padding {
        right: SP3,
        ..Padding::ZERO
    });
    Half {
        fill: tint(look, text.mark, 9.0),
        content: pointed(content.into(), comment),
    }
}

fn backdrop<'a, M: 'a>(width: Length, fill: Option<Color>) -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(width)
        .style(move |_| container::Style {
            background: fill.map(Background::Color),
            ..container::Style::default()
        })
        .into()
}

/// The two sides of a row with a seam between them. The tints and the seam are as tall as the taller side.
pub fn diff_pair<'a, M: 'a>(look: &Look, left: Half<'a, M>, right: Half<'a, M>) -> Element<'a, M> {
    let under = row![
        backdrop(Length::FillPortion(1), left.fill),
        backdrop(Length::Fixed(1.0), Some(look.line)),
        backdrop(Length::FillPortion(1), right.fill),
    ];
    let over = row![
        container(left.content).width(Length::FillPortion(1)),
        Space::new().width(Length::Fixed(1.0)),
        container(right.content).width(Length::FillPortion(1)),
    ];
    iced::widget::stack![over].push_under(under).into()
}

/// A comment thread's surface; a resolved one has none.
pub fn thread_card<'a, M: 'a>(
    look: &Look,
    resolved: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = (!resolved).then_some(look.p.surface);
    container(content)
        .width(Length::Fill)
        .padding(SP3)
        .style(move |_| container::Style {
            background: fill.map(Background::Color),
            border: Border {
                radius: R_TILE.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The box around a saved draft.
pub fn draft_box<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.hover;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A full-width band on the surface colour: the bar of drafts waiting to be sent.
pub fn surface_band<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.surface;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP6]))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        })
        .into()
}
