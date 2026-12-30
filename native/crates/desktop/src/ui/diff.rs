//! A changed file's lines: inline with what was taken out above what replaced it, or the two versions side by side.

use super::code_layout::line_height;
use super::code_view::rich;
use super::look::{alpha, Look};
use super::tokens::{R_MICRO, SP2};
use dawsha_editor::{editor_colors, EditorColors, Span};
use iced::alignment::Horizontal;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{column, container, responsive, row, scrollable, text, Space};
use iced::{Background, Border, Color, Element, Length, Pixels};
use std::rc::Rc;

const HUNK: f32 = 24.0;
const NUMBER: f32 = 44.0;
const BAR: f32 = 2.0;
const MARK: f32 = 18.0;

/// What goes under a line: it starts at the text column and ends where the scroll bar would begin.
fn under_line<M: 'static>(under: Element<'static, M>, width: Length) -> Element<'static, M> {
    container(under)
        .width(width)
        .padding(iced::Padding {
            left: HUNK + MARK * 2.0 + NUMBER + SP2 * 2.0 + BAR,
            right: SP2,
            ..iced::Padding::ZERO
        })
        .into()
}
/// The width of one mono character for each point of text size.
const ADVANCE: f32 = 0.62;

/// What happened to a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMark {
    /// In both versions.
    Same,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

/// One line to draw.
#[derive(Debug, Clone)]
pub struct DiffLine {
    /// Its number in the new version (side by side: in its own version).
    pub number: Option<usize>,
    /// The line's text.
    pub text: String,
    /// Its syntax colours.
    pub spans: Vec<Span>,
    /// Added, removed or unchanged.
    pub mark: DiffMark,
    /// The change that starts here, for the button that acts on it.
    pub hunk: Option<usize>,
}

/// What a screen adds to one line of the new version.
pub struct LineExtras<M: 'static> {
    /// Starts a review comment on the line.
    pub add: Option<M>,
    /// Who wrote the line.
    pub mark: Option<Element<'static, M>>,
    /// Comments shown under the line.
    pub under: Option<Element<'static, M>>,
}

/// Gives the extras of a line, by its number in the new version.
pub type Extras<M> = Option<Rc<dyn Fn(usize, DiffMark) -> LineExtras<M>>>;

fn add_button<M: Clone + 'static>(look: &Look, height: f32, on_press: M) -> Element<'static, M> {
    let look = *look;
    let glyph = container(super::icon_sized(super::icons::PLUS, 12.0, look.p.text3))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(glyph)
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(height.min(16.0)))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            )
            .then_some(Background::Color(look.hover)),
            border: Border {
                radius: R_MICRO.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        });
    super::button::tip_on(&look, button, "Add a review comment on this line")
}

/// The gutter before a line (who wrote it, and the + for a comment), and what goes under the line.
fn gutter_of<M: Clone + 'static>(
    look: &Look,
    height: f32,
    line: Option<&DiffLine>,
    extras: &Extras<M>,
) -> (Option<Element<'static, M>>, Option<Element<'static, M>>) {
    let Some(extras) = extras else {
        return (None, None);
    };
    let found = line.and_then(|line| {
        (line.mark != DiffMark::Removed)
            .then(|| line.number.map(|number| extras(number, line.mark)))
            .flatten()
    });
    let (add, mark, under) = match found {
        Some(found) => (found.add, found.mark, found.under),
        None => (None, None, None),
    };
    let cell = |content: Option<Element<'static, M>>| {
        container(content.unwrap_or_else(|| Space::new().into()))
            .center_x(Length::Fixed(MARK))
            .center_y(Length::Fixed(height))
    };
    let lead = row![
        cell(mark),
        cell(add.map(|add| add_button(look, height, add))),
    ];
    (Some(lead.into()), under)
}

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

fn filled<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    color: Color,
    width: Length,
    height: f32,
) -> Element<'a, M> {
    container(content)
        .width(width)
        .height(Length::Fixed(height))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .into()
}

fn wash(look: &Look, mark: DiffMark) -> (Color, Color) {
    match mark {
        DiffMark::Same => (Color::TRANSPARENT, Color::TRANSPARENT),
        DiffMark::Added => (alpha(look.added(), 13.0), look.added()),
        DiffMark::Removed => (alpha(look.p.err, 13.0), look.p.err),
    }
}

/// The number, the change bar and the words of one line.
fn cells<M: 'static>(
    look: &Look,
    line: &DiffLine,
    colors: EditorColors,
    font_size: f32,
) -> Element<'static, M> {
    let height = line_height(font_size);
    let (tint, bar) = wash(look, line.mark);
    let number = text(line.number.map(|n| n.to_string()).unwrap_or_default())
        .size(font_size)
        .line_height(text::LineHeight::Absolute(Pixels(height)))
        .font(super::fonts::mono())
        .color(Color {
            a: 0.55,
            ..rgb(colors.gutter)
        })
        .width(Length::Fixed(NUMBER))
        .align_x(Horizontal::Right);
    let words = rich(&line.text, &line.spans, colors, font_size);
    let body = row![
        number,
        Space::new().width(Length::Fixed(SP2)),
        filled(Space::new(), bar, Length::Fixed(BAR), height),
        Space::new().width(Length::Fixed(SP2)),
        words,
    ];
    filled(body, tint, Length::Fill, height)
}

fn hunk_button<M: Clone + 'static>(look: &Look, height: f32, on_press: M) -> Element<'static, M> {
    let look = *look;
    let glyph = container(super::icon_sized(super::icons::MORE, 14.0, look.p.text2))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(glyph)
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(height.min(18.0)))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(match status {
                iced::widget::button::Status::Hovered => look.hover,
                iced::widget::button::Status::Pressed => look.press,
                _ => look.fill_neutral,
            })),
            border: Border {
                radius: R_MICRO.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        });
    super::button::tip_on(&look, button, "Stage or discard this change")
}

fn scroller<M: 'static>(
    content: impl Into<Element<'static, M>>,
    colors: EditorColors,
    direction: Direction,
) -> Element<'static, M> {
    let ink = rgb(colors.foreground);
    scrollable(content)
        .direction(direction)
        .style(move |theme, status| {
            let mut style = scrollable::default(theme, status);
            let rail = scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    background: Background::Color(Color { a: 0.18, ..ink }),
                    border: Border {
                        radius: R_MICRO.into(),
                        ..Border::default()
                    },
                },
            };
            style.vertical_rail = rail;
            // Opaque: the line under the bar must not show around it.
            style.horizontal_rail = scrollable::Rail {
                background: Some(Background::Color(rgb(colors.background))),
                ..rail
            };
            style.container = container::Style::default();
            style
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn surface<M: 'static>(
    content: impl Into<Element<'static, M>>,
    colors: EditorColors,
) -> Element<'static, M> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO.top(SP2))
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb(colors.background))),
            ..container::Style::default()
        })
        .into()
}

/// The room above and below the lines of [`card`].
pub const CARD_PAD: f32 = SP2;

/// A few changed lines on the theme's own ground, for a dialog: no gutter for buttons, round corners.
pub fn card<M: Clone + 'static>(
    look: &Look,
    dark: bool,
    font_size: f32,
    lines: Vec<DiffLine>,
    height: f32,
) -> Element<'static, M> {
    let look = *look;
    let bytes = |color: Color| {
        let [r, g, b, _] = color.into_rgba8();
        [r, g, b]
    };
    let ground = look.p.bg;
    let colors = EditorColors {
        background: bytes(ground),
        foreground: bytes(look.p.text),
        gutter: bytes(look.p.text3),
        ..editor_colors(dark)
    };
    let content = responsive(move |size| {
        let longest = lines.iter().map(|l| l.text.chars().count()).max();
        let need = NUMBER + SP2 * 3.0 + longest.unwrap_or(0) as f32 * font_size * ADVANCE;
        let width = need.max(size.width);
        let mut rows = column![];
        for line in &lines {
            let line = container(cells(&look, line, colors, font_size));
            rows = rows.push(line.width(Length::Fixed(width)));
        }
        let direction = Direction::Both {
            vertical: bar_width(),
            horizontal: bar_width(),
        };
        scroller(rows, colors, direction)
    });
    super::plate::plate(content, ground, super::tokens::R_CONTROL)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding(iced::Padding::ZERO.top(CARD_PAD).bottom(CARD_PAD))
        .into()
}

const SCROLLBAR: f32 = 8.0;

fn bar_width() -> Scrollbar {
    Scrollbar::new()
        .width(SCROLLBAR)
        .scroller_width(SCROLLBAR)
        .spacing(0)
}

/// One column: every line once, with a button in the gutter where a change begins.
pub fn inline<M: Clone + 'static>(
    look: &Look,
    dark: bool,
    font_size: f32,
    lines: Vec<DiffLine>,
    on_hunk: Option<Rc<dyn Fn(usize) -> M>>,
    extras: Extras<M>,
) -> Element<'static, M> {
    let look = *look;
    let colors = editor_colors(dark);
    let lines = Rc::new(lines);
    let content = responsive(move |size| {
        let longest = lines.iter().map(|l| l.text.chars().count()).max();
        let need = HUNK + NUMBER + SP2 * 3.0 + longest.unwrap_or(0) as f32 * font_size * ADVANCE;
        let marks = if extras.is_some() { MARK * 2.0 } else { 0.0 };
        let width = (need + marks).max(size.width);
        let height = line_height(font_size);
        let mut rows = column![];
        for line in lines.iter() {
            let gutter: Element<'static, M> = match (line.hunk, &on_hunk) {
                (Some(index), Some(on_hunk)) => hunk_button(&look, height, on_hunk(index)),
                _ => Space::new().into(),
            };
            let (lead, under) = gutter_of(&look, height, Some(line), &extras);
            let mut drawn = row![container(gutter)
                .width(Length::Fixed(HUNK))
                .height(Length::Fixed(height))
                .center_x(Length::Fixed(HUNK)),];
            if let Some(lead) = lead {
                drawn = drawn.push(lead);
            }
            rows = rows.push(
                drawn
                    .push(cells(&look, line, colors, font_size))
                    .width(Length::Fixed(width)),
            );
            if let Some(under) = under {
                rows = rows.push(under_line(under, Length::Fixed(size.width)));
            }
        }
        let direction = Direction::Both {
            vertical: bar_width(),
            horizontal: bar_width(),
        };
        let shown = scroller(rows, colors, direction);
        if width <= size.width {
            return shown;
        }
        // Whole lines above the sideways bar, so it never leaves half of one.
        let whole = ((size.height - SCROLLBAR) / height).floor() * height + SCROLLBAR;
        container(shown)
            .height(Length::Fixed(whole.max(SCROLLBAR)))
            .into()
    });
    surface(content, colors)
}

/// The old version beside the new one, one seam between them.
pub fn side_by_side<M: Clone + 'static>(
    look: &Look,
    dark: bool,
    font_size: f32,
    rows: Vec<(Option<usize>, Option<DiffLine>, Option<DiffLine>)>,
    on_hunk: Option<Rc<dyn Fn(usize) -> M>>,
    extras: Extras<M>,
) -> Element<'static, M> {
    let look = *look;
    let colors = editor_colors(dark);
    let height = line_height(font_size);
    let mut body = column![];
    for (hunk, left, right) in rows {
        let side = |line: Option<DiffLine>| -> Element<'static, M> {
            match line {
                Some(line) => container(cells(&look, &line, colors, font_size))
                    .width(Length::FillPortion(1))
                    .clip(true)
                    .into(),
                None => filled(
                    Space::new(),
                    Color {
                        a: 0.04,
                        ..rgb(colors.foreground)
                    },
                    Length::FillPortion(1),
                    height,
                ),
            }
        };
        let gutter: Element<'static, M> = match (hunk, &on_hunk) {
            (Some(index), Some(on_hunk)) => hunk_button(&look, height, on_hunk(index)),
            _ => Space::new().into(),
        };
        let (lead, under) = gutter_of(&look, height, right.as_ref(), &extras);
        let mut drawn = row![container(gutter)
            .width(Length::Fixed(HUNK))
            .height(Length::Fixed(height))
            .center_x(Length::Fixed(HUNK)),];
        if let Some(lead) = lead {
            drawn = drawn.push(lead);
        }
        body = body.push(drawn.extend([
            side(left),
            filled(Space::new(), look.seam, Length::Fixed(1.0), height),
            side(right),
        ]));
        if let Some(under) = under {
            body = body.push(under_line(under, Length::Fill));
        }
    }
    let direction = Direction::Vertical(bar_width());
    surface(scroller(body, colors, direction), colors)
}
