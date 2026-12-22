//! Syntax-coloured source lines and the editor surface used inside the Files screen.

use super::code_layout::{
    boundaries, line_height, selection_runs, BASE_MARK, NUMBER_WIDTH, PAD_TOP, TEXT_LEFT,
};
use crate::app::files::editor::EditorDocument;
use crate::app::Msg;
use crate::files_ui::{viewer_id, FilesMsg};
use crate::theme::Palette;
use dawsha_editor::{editor_colors, EditorColors, Selection, Span};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::Span as TextSpan;
use iced::widget::{column, container, responsive, row, scrollable, stack, text, Space};
use iced::{Color, Element, Length, Pixels};
use std::rc::Rc;

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

fn alpha(color: [u8; 3], a: f32) -> Color {
    Color { a, ..rgb(color) }
}

/// Whether the palette is a dark one, which picks the editor's colour scheme.
fn is_dark(palette: Palette) -> bool {
    let c = palette.surface;
    c.r + c.g + c.b < 1.5
}

/// Renders a live editor document without changing its syntax or selection colours.
pub fn editor(
    document: &EditorDocument,
    focused: bool,
    dark: bool,
    font_size: f32,
) -> Element<'static, Msg> {
    let buffer = document.editor.buffer();
    let lines: Vec<String> = (0..buffer.line_count())
        .filter_map(|line| buffer.line(line))
        .collect();
    let mut highlighter = dawsha_editor::SyntaxHighlighter::new(document.language, dark);
    highlighter.update(&lines, 0);
    let caret = focused.then(|| buffer.position_of(document.editor.selections().primary().head));
    let rows: Vec<Line> = lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let start = buffer.line_start(index).unwrap_or(0);
            Line {
                spans: highlighter.spans(index).to_vec(),
                selected: selected_columns(&line, start, document.editor.selections().items()),
                caret: caret.filter(|at| at.line == index).map(|at| at.column),
                text: line,
            }
        })
        .collect();
    let surface = surface(rows, None, dark, font_size);
    iced::widget::mouse_area(surface)
        .on_move(|point| Msg::Files(FilesMsg::EditorPointerMoved(point)))
        .on_press(Msg::Files(FilesMsg::EditorPointerPressed))
        .on_release(Msg::Files(FilesMsg::EditorPointerReleased))
        .into()
}

/// Renders a read-only source file with the editor's existing syntax colours.
pub fn file_lines(
    lines: &[String],
    spans: &[Vec<Span>],
    note: Option<&str>,
    palette: Palette,
) -> Element<'static, Msg> {
    let rows = lines
        .iter()
        .enumerate()
        .map(|(index, line)| Line {
            text: line.clone(),
            spans: spans.get(index).cloned().unwrap_or_default(),
            selected: Vec::new(),
            caret: None,
        })
        .collect();
    surface(rows, note.map(str::to_owned), is_dark(palette), 13.0)
}

struct Line {
    text: String,
    spans: Vec<Span>,
    /// Selected character ranges within the line.
    selected: Vec<(usize, usize)>,
    /// The column of the caret, when it is on this line.
    caret: Option<usize>,
}

fn selected_columns(line: &str, start: usize, selections: &[Selection]) -> Vec<(usize, usize)> {
    let length = line.chars().count();
    selections
        .iter()
        .filter(|selection| selection.end() > start && selection.start() < start + length)
        .map(|selection| {
            (
                selection.start().saturating_sub(start),
                (selection.end() - start).min(length),
            )
        })
        .collect()
}

/// Thin scrollers in the editor's own ink, with no rail behind them.
fn scroller_style(
    ink: Color,
    theme: &iced::Theme,
    status: scrollable::Status,
) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let held = matches!(
        status,
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. }
    );
    let rail = scrollable::Rail {
        background: None,
        border: iced::Border::default(),
        scroller: scrollable::Scroller {
            background: iced::Background::Color(Color {
                a: if held { 0.35 } else { 0.18 },
                ..ink
            }),
            border: iced::Border {
                radius: 4.0.into(),
                ..iced::Border::default()
            },
        },
    };
    style.vertical_rail = rail;
    style.horizontal_rail = rail;
    style.container = iced::widget::container::Style::default();
    style
}

/// The scrolling editor surface. Nothing in a row takes room from the text, so no line moves when the
/// caret or a selection comes or goes.
fn surface(
    lines: Vec<Line>,
    note: Option<String>,
    dark: bool,
    font_size: f32,
) -> Element<'static, Msg> {
    let lines = Rc::new(lines);
    let colors = editor_colors(dark);
    let content = responsive(move |size| {
        let longest = lines
            .iter()
            .map(|line| line.text.chars().count())
            .max()
            .unwrap_or(0);
        let width = (TEXT_LEFT + longest as f32 * font_size * 0.62 + 32.0).max(size.width);
        let mut rows = column![Space::new().height(Length::Fixed(PAD_TOP))];
        for (index, line) in lines.iter().enumerate() {
            rows = rows.push(line_row(index, line, width, colors, font_size));
        }
        if let Some(note) = &note {
            rows = rows.push(
                container(
                    text(note.clone())
                        .size(font_size)
                        .color(alpha(colors.foreground, 0.6)),
                )
                .padding(iced::Padding::ZERO.left(TEXT_LEFT)),
            );
        }
        scrollable(rows)
            .id(viewer_id())
            .direction(Direction::Both {
                vertical: Scrollbar::new().width(8).scroller_width(8),
                horizontal: Scrollbar::new().width(8).scroller_width(8),
            })
            .style(move |theme, status| scroller_style(rgb(colors.foreground), theme, status))
            .width(Length::Fill)
            .height(Length::Fill)
            .on_scroll(|viewport| {
                let offset = viewport.absolute_offset();
                Msg::Files(FilesMsg::EditorScrolledTo(
                    offset.x,
                    offset.y,
                    viewport.bounds().height,
                ))
            })
            .into()
    });
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(rgb(colors.background))),
            ..container::Style::default()
        })
        .into()
}

fn fill(x: f32, width: f32, height: f32, color: Color) -> Element<'static, Msg> {
    row![
        Space::new().width(Length::Fixed(x.max(0.0))),
        container(Space::new())
            .width(Length::Fixed(width.max(0.0)))
            .height(Length::Fixed(height))
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(color)),
                ..container::Style::default()
            }),
    ]
    .into()
}

fn line_row(
    index: usize,
    line: &Line,
    width: f32,
    colors: EditorColors,
    font_size: f32,
) -> Element<'static, Msg> {
    let height = line_height(font_size);
    let active = line.caret.is_some();
    let number_font = iced::Font {
        weight: if active {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Normal
        },
        ..super::fonts::mono()
    };
    let ink = if active {
        rgb(colors.gutter_active)
    } else {
        alpha(colors.gutter, 0.55)
    };
    let number = text((index + 1).to_string())
        .size(font_size)
        .line_height(text::LineHeight::Absolute(Pixels(height)))
        .font(number_font)
        .color(ink)
        .width(Length::Fixed(NUMBER_WIDTH))
        .align_x(iced::alignment::Horizontal::Right);
    let highlight = if active {
        alpha(colors.foreground, 0.04)
    } else {
        Color::TRANSPARENT
    };
    let mut layers = stack![fill(0.0, width, height, highlight)];
    for (start, end) in &line.selected {
        for (x, run) in selection_runs(&line.text, *start, *end, font_size) {
            layers = layers.push(fill(TEXT_LEFT + x, run, height, rgb(colors.selection)));
        }
    }
    layers = layers.push(row![
        number,
        Space::new().width(Length::Fixed(TEXT_LEFT - NUMBER_WIDTH)),
        rich(&line.text, &line.spans, colors, font_size),
    ]);
    if let Some(column) = line.caret {
        let edges = boundaries(&line.text, font_size);
        let x = edges
            .get(column.min(edges.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0.0);
        layers = layers.push(fill(TEXT_LEFT + x - 0.5, 1.5, height, rgb(colors.caret)));
    }
    container(layers)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

/// The line's text in its own order, coloured by its spans; the shaper orders right-to-left runs.
pub(super) fn rich<M: 'static>(
    line: &str,
    styles: &[Span],
    colors: EditorColors,
    font_size: f32,
) -> Element<'static, M> {
    let chars: Vec<char> = line.chars().collect();
    let fallback = rgb(colors.foreground);
    let piece = |from: usize, to: usize, color: Color| -> TextSpan<'static, ()> {
        TextSpan::new(chars[from..to].iter().collect::<String>()).color(color)
    };
    let mut spans: Vec<TextSpan<'static, ()>> =
        vec![TextSpan::new(BASE_MARK.to_string()).color(fallback)];
    let mut at = 0;
    for style in styles {
        let start = style.start.min(chars.len()).max(at);
        let end = style.end.min(chars.len()).max(start);
        if start > at {
            spans.push(piece(at, start, fallback));
        }
        if end > start {
            spans.push(piece(start, end, rgb(style.color)));
        }
        at = end;
    }
    if at < chars.len() {
        spans.push(piece(at, chars.len(), fallback));
    }
    text::Rich::with_spans(spans)
        .size(font_size)
        .line_height(text::LineHeight::Absolute(Pixels(line_height(font_size))))
        .font(super::fonts::mono())
        .wrapping(text::Wrapping::None)
        .into()
}
