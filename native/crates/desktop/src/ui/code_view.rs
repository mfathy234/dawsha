//! Syntax-coloured source lines and the editor surface used inside the Files screen.

use crate::app::files::editor::EditorDocument;
use crate::app::Msg;
use crate::files_ui::{viewer_id, FilesMsg};
use crate::theme::Palette;
use crate::ui::Look;
use dawsha_editor::{Selection, Span};
use iced::widget::{column, container, row, scrollable, text, text::Span as TextSpan};
use iced::{Color, Element, Font, Length, Padding};

/// Renders a live editor document without changing its syntax or selection colours.
pub fn editor(
    document: &EditorDocument,
    focused: bool,
    palette: Palette,
    dark: bool,
    font_size: f32,
) -> Element<'static, Msg> {
    let buffer = document.editor.buffer();
    let lines: Vec<String> = (0..buffer.line_count())
        .filter_map(|line| buffer.line(line))
        .collect();
    let mut highlighter = dawsha_editor::SyntaxHighlighter::new(document.language, dark);
    highlighter.update(&lines, 0);
    let caret = buffer.position_of(document.editor.selections().primary().head);
    let look = Look::new(palette);
    let mut rows = column![].spacing(0);
    for (line_index, line) in lines.iter().enumerate() {
        let start = buffer.line_start(line_index).unwrap_or(0);
        let styles = highlighter.spans(line_index).to_vec();
        let active = focused && caret.line == line_index;
        let number = crate::ui::t(&look, crate::ui::Role::MonoSm, (line_index + 1).to_string())
            .width(Length::Fixed(48.0));
        let rendered = editor_line(
            line,
            start,
            &styles,
            document.editor.selections().items(),
            active.then_some(caret.column),
            font_size,
            palette,
        );
        rows = rows.push(
            container(row![number, rendered].spacing(crate::ui::tokens::SP3))
                .width(Length::Fill)
                .style(move |_| iced::widget::container::Style {
                    background: active.then_some(iced::Background::Color(palette.raised)),
                    ..iced::widget::container::Style::default()
                }),
        );
    }
    let scroll = scrollable(container(rows).padding(Padding::from([
        crate::ui::tokens::SP3,
        crate::ui::tokens::SP4,
    ])))
    .id(viewer_id())
    .height(Length::Fill)
    .on_scroll(|viewport| {
        let offset = viewport.absolute_offset();
        Msg::Files(FilesMsg::EditorScrolled(offset.y, viewport.bounds().height))
    });
    iced::widget::mouse_area(scroll)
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
    let look = Look::new(palette);
    let mut content = column![].spacing(crate::ui::tokens::SP1);
    for (index, line) in lines.iter().enumerate() {
        let styles = spans.get(index).map(Vec::as_slice).unwrap_or_default();
        content = content.push(
            row![
                crate::ui::tc(
                    &look,
                    crate::ui::Role::MonoSm,
                    crate::ui::Ink::Text3,
                    (index + 1).to_string()
                )
                .width(Length::Fixed(48.0)),
                rich_line(line, styles, palette.text),
            ]
            .spacing(crate::ui::tokens::SP3),
        );
    }
    if let Some(note) = note {
        content = content.push(crate::ui::tc(
            &look,
            crate::ui::Role::Secondary,
            crate::ui::Ink::Text3,
            note.to_owned(),
        ));
    }
    scrollable(container(content).padding(Padding::from([
        crate::ui::tokens::SP3,
        crate::ui::tokens::SP4,
    ])))
    .id(viewer_id())
    .height(Length::Fill)
    .into()
}

fn editor_line(
    line: &str,
    line_start: usize,
    styles: &[Span],
    selections: &[Selection],
    caret: Option<usize>,
    font_size: f32,
    palette: Palette,
) -> Element<'static, Msg> {
    let chars: Vec<char> = line.chars().collect();
    let order = dawsha_editor::bidi::visual_order(line);
    let caret_cell = caret.map(|column| dawsha_editor::bidi::caret_cell(line, column));
    let mut spans: Vec<TextSpan<'static, ()>> = Vec::new();
    for cell in 0..=order.len() {
        if caret_cell == Some(cell) {
            spans.push(TextSpan::new("│").color(palette.accent));
        }
        let Some(char_index) = order.get(cell).copied() else {
            continue;
        };
        let color = styles
            .iter()
            .find(|style| style.start <= char_index && char_index < style.end)
            .map(|style| Color::from_rgb8(style.color[0], style.color[1], style.color[2]))
            .unwrap_or(palette.text);
        let selected = selections.iter().any(|selection| {
            line_start + char_index >= selection.start()
                && line_start + char_index < selection.end()
        });
        let content = chars.get(char_index).copied().unwrap_or(' ').to_string();
        let span = TextSpan::new(content).color(color);
        spans.push(if selected {
            span.background(palette.accent)
        } else {
            span
        });
    }
    text::Rich::with_spans(spans)
        .size(font_size)
        .font(Font::MONOSPACE)
        .width(Length::Fill)
        .into()
}

fn rich_line(line: &str, styles: &[Span], fallback: Color) -> Element<'static, Msg> {
    let chars: Vec<char> = line.chars().collect();
    let mut spans: Vec<TextSpan<'static, ()>> = Vec::new();
    let mut at = 0;
    for style in styles {
        let start = style.start.min(chars.len()).max(at);
        let end = style.end.min(chars.len()).max(start);
        if start > at {
            spans.push(TextSpan::new(chars[at..start].iter().collect::<String>()).color(fallback));
        }
        if end > start {
            spans.push(
                TextSpan::new(chars[start..end].iter().collect::<String>()).color(
                    Color::from_rgb8(style.color[0], style.color[1], style.color[2]),
                ),
            );
        }
        at = end;
    }
    if at < chars.len() {
        spans.push(TextSpan::new(chars[at..].iter().collect::<String>()).color(fallback));
    }
    text::Rich::with_spans(spans).width(Length::Fill).into()
}
