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
        DiffMark::Added => (alpha(look.p.accent, 13.0), look.p.accent),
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
            style.horizontal_rail = rail;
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

fn bar_width() -> Scrollbar {
    Scrollbar::new().width(8).scroller_width(8)
}

/// One column: every line once, with a button in the gutter where a change begins.
pub fn inline<M: Clone + 'static>(
    look: &Look,
    dark: bool,
    font_size: f32,
    lines: Vec<DiffLine>,
    on_hunk: Option<Rc<dyn Fn(usize) -> M>>,
) -> Element<'static, M> {
    let look = *look;
    let colors = editor_colors(dark);
    let lines = Rc::new(lines);
    let content = responsive(move |size| {
        let longest = lines.iter().map(|l| l.text.chars().count()).max();
        let need = HUNK + NUMBER + SP2 * 3.0 + longest.unwrap_or(0) as f32 * font_size * ADVANCE;
        let width = need.max(size.width);
        let height = line_height(font_size);
        let mut rows = column![];
        for line in lines.iter() {
            let gutter: Element<'static, M> = match (line.hunk, &on_hunk) {
                (Some(index), Some(on_hunk)) => hunk_button(&look, height, on_hunk(index)),
                _ => Space::new().into(),
            };
            rows = rows.push(
                row![
                    container(gutter)
                        .width(Length::Fixed(HUNK))
                        .height(Length::Fixed(height))
                        .center_x(Length::Fixed(HUNK)),
                    cells(&look, line, colors, font_size),
                ]
                .width(Length::Fixed(width)),
            );
        }
        let direction = Direction::Both {
            vertical: bar_width(),
            horizontal: bar_width(),
        };
        scroller(rows, colors, direction)
    });
    surface(content, colors)
}

/// The old version beside the new one, one seam between them.
pub fn side_by_side<M: 'static>(
    look: &Look,
    dark: bool,
    font_size: f32,
    rows: Vec<(Option<DiffLine>, Option<DiffLine>)>,
) -> Element<'static, M> {
    let look = *look;
    let colors = editor_colors(dark);
    let height = line_height(font_size);
    let mut body = column![];
    for (left, right) in rows {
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
        body = body.push(row![
            side(left),
            filled(Space::new(), look.seam, Length::Fixed(1.0), height),
            side(right),
        ]);
    }
    let direction = Direction::Vertical(bar_width());
    surface(scroller(body, colors, direction), colors)
}
