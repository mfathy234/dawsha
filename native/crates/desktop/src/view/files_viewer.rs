//! The read-only file tab view; the later editor can replace this module without changing Files state.

use crate::app::Msg;
use crate::files_ui::{viewer_id, FilesMsg, FilesState, TabBody};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, scrollable, text, text::Span, Space};
use iced::{Color, Element, Length, Padding};

/// Draws the selected file with line numbers and syntax colours, or the viewer's current empty state.
pub(super) fn viewer(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let Some(tab) = state.active.and_then(|index| state.tabs.get(index)) else {
        return container(text("Open a file to view it.").size(13).color(p.text3))
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    };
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
    let mut bar = row![].spacing(4).padding(Padding::from([5.0, 8.0]));
    for (index, tab) in state.tabs.iter().enumerate() {
        let selected = state.active == Some(index);
        bar = bar.push(
            button(text(tab.path.clone()).size(12).color(p.text))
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
    bar.push(Space::new().width(Length::Fill)).into()
}
