//! The read-only file tab view; the later editor can replace this module without changing Files state.

use crate::app::files::editor::EditorDocument;
use crate::app::Msg;
use crate::files_ui::{viewer_id, FilesMsg, FilesState, TabBody};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, scrollable, text, text::Span, Space};
use iced::{Color, Element, Font, Length, Padding};

/// Draws the selected file with line numbers and syntax colours, or the viewer's current empty state.
pub(super) fn viewer(
    state: &FilesState,
    p: Palette,
    dark: bool,
    font_size: f32,
) -> Element<'_, Msg> {
    let Some(tab) = state.active.and_then(|index| state.tabs.get(index)) else {
        return container(text("Open a file to view it.").size(13).color(p.text3))
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    };
    if let Some(document) = state.editors.get(&tab.path) {
        return editor_view(document, state.editor_focus, p, dark, font_size);
    }
    let body = match &tab.body {
        TabBody::Loading => column![text("Opening file…").size(13).color(p.text2)],
        TabBody::Failed(error) => column![text(error.clone()).size(13).color(p.err)],
        TabBody::Ready(file) if file.note.is_some() && file.lines.is_empty() => {
            column![text(file.note.clone().unwrap_or_default())
                .size(13)
                .color(p.text2)]
        }
        TabBody::Ready(file) => {
            let mut lines = column![].spacing(1);
            for (index, line) in file.lines.iter().enumerate() {
                let number = index + 1;
                let spans = file.spans.get(index).map(Vec::as_slice).unwrap_or_default();
                lines = lines.push(
                    row![
                        text(number.to_string())
                            .size(12)
                            .color(p.text3)
                            .width(Length::Fixed(48.0)),
                        rich_line(line, spans, p.text),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Start),
                );
            }
            if let Some(note) = &file.note {
                lines = lines.push(text(note.clone()).size(12).color(p.text3));
            }
            lines
        }
    };
    scrollable(container(body).padding(Padding::from([10.0, 12.0])))
        .id(viewer_id())
        .height(Length::Fill)
        .into()
}

fn editor_view(
    document: &EditorDocument,
    focused: bool,
    p: Palette,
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
    let mut rows = column![].spacing(0);
    for (line_index, line) in lines.iter().enumerate() {
        let start = buffer.line_start(line_index).unwrap_or(0);
        let styles = highlighter.spans(line_index).to_vec();
        let is_active = focused && caret.line == line_index;
        let line_number = text((line_index + 1).to_string())
            .size(font_size)
            .font(Font::MONOSPACE)
            .color(p.text3)
            .width(Length::Fixed(48.0));
        let rendered = rich_editor_line(
            line,
            start,
            &styles,
            document.editor.selections().items(),
            is_active.then_some(caret.column),
            font_size,
            p,
        );
        let row_content = row![line_number, rendered]
            .spacing(10)
            .align_y(iced::Alignment::Start);
        rows = rows.push(container(row_content).width(Length::Fill).style(move |_| {
            iced::widget::container::Style {
                background: is_active.then_some(iced::Background::Color(p.raised)),
                ..iced::widget::container::Style::default()
            }
        }));
    }
    let editor = scrollable(container(rows).padding(Padding::from([10.0, 12.0])))
        .id(viewer_id())
        .height(Length::Fill)
        .on_scroll(|viewport| {
            let offset = viewport.absolute_offset();
            Msg::Files(FilesMsg::EditorScrolled(offset.y, viewport.bounds().height))
        });
    iced::widget::mouse_area(editor)
        .on_move(|point| Msg::Files(FilesMsg::EditorPointerMoved(point)))
        .on_press(Msg::Files(FilesMsg::EditorPointerPressed))
        .on_release(Msg::Files(FilesMsg::EditorPointerReleased))
        .into()
}

fn rich_editor_line(
    line: &str,
    line_start: usize,
    styles: &[dawsha_editor::Span],
    selections: &[dawsha_editor::Selection],
    caret: Option<usize>,
    font_size: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let chars: Vec<char> = line.chars().collect();
    let order = dawsha_editor::bidi::visual_order(line);
    let caret_cell = caret.map(|column| dawsha_editor::bidi::caret_cell(line, column));
    let mut spans: Vec<Span<'static, ()>> = Vec::new();
    for cell in 0..=order.len() {
        if caret_cell == Some(cell) {
            spans.push(Span::new("│").color(p.accent));
        }
        let Some(char_index) = order.get(cell).copied() else {
            continue;
        };
        let color = styles
            .iter()
            .find(|style| style.start <= char_index && char_index < style.end)
            .map(|style| Color::from_rgb8(style.color[0], style.color[1], style.color[2]))
            .unwrap_or(p.text);
        let selected = selections.iter().any(|selection| {
            line_start + char_index >= selection.start()
                && line_start + char_index < selection.end()
        });
        let content = chars.get(char_index).copied().unwrap_or(' ').to_string();
        let span = Span::new(content).color(color);
        spans.push(if selected {
            span.background(p.accent)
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

fn rich_line(line: &str, styles: &[dawsha_editor::Span], fallback: Color) -> Element<'static, Msg> {
    let chars: Vec<char> = line.chars().collect();
    let mut spans: Vec<Span<'static, ()>> = Vec::new();
    let mut at = 0;
    for style in styles {
        let start = style.start.min(chars.len()).max(at);
        let end = style.end.min(chars.len()).max(start);
        if start > at {
            spans.push(Span::new(chars[at..start].iter().collect::<String>()).color(fallback));
        }
        if end > start {
            spans.push(
                Span::new(chars[start..end].iter().collect::<String>()).color(Color::from_rgb8(
                    style.color[0],
                    style.color[1],
                    style.color[2],
                )),
            );
        }
        at = end;
    }
    if at < chars.len() {
        spans.push(Span::new(chars[at..].iter().collect::<String>()).color(fallback));
    }
    text::Rich::with_spans(spans)
        .size(12)
        .width(Length::Fill)
        .into()
}

/// Tabs for files that are open, with a close action on each tab.
pub(super) fn tabs(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let mut bar = row![].spacing(6).padding(Padding::from([5.0, 8.0]));
    for (index, tab) in state.tabs.iter().enumerate() {
        let selected = state.active == Some(index);
        bar = bar.push(
            button(
                text(format!(
                    "{}{}",
                    tab.path,
                    if state
                        .editors
                        .get(&tab.path)
                        .is_some_and(EditorDocument::is_dirty)
                    {
                        " •"
                    } else {
                        ""
                    }
                ))
                .size(12)
                .color(p.text),
            )
            .padding(Padding::from([4.0, 8.0]))
            .style(move |_, status| crate::view::widgets::control(p, status, selected))
            .on_press(Msg::Files(FilesMsg::ActivateTab(index))),
        );
        bar = bar.push(
            button(text("×").size(12).color(p.text3))
                .padding(Padding::from([4.0, 6.0]))
                .style(move |_, status| crate::view::widgets::control(p, status, false))
                .on_press(Msg::Files(FilesMsg::CloseTab(index))),
        );
    }
    bar.push(Space::new().width(Length::Fill)).wrap().into()
}
