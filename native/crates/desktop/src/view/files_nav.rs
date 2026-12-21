//! The Files editor's hover card and clickable code navigation results.

use super::widgets::control;
use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, text, TextInput};
use iced::{Element, Length, Padding};

/// Draws the current hover card or navigation result list above the editor.
pub(super) fn overlay(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    if let Some(rename) = &state.nav_rename {
        let mut body = column![
            text(format!("Rename {}", rename.old_name))
                .size(13)
                .color(p.text),
            TextInput::new("New name", &rename.new_name)
                .on_input(|value| Msg::Files(FilesMsg::NavigationRenameName(value)))
                .padding(6),
            row![
                button(text("Preview").size(12).color(p.text))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::NavigationRenamePreview)),
                button(text("Apply").size(12).color(p.text))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::NavigationRenameApply)),
                button(text("Cancel").size(12).color(p.text))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::NavigationRenameCancel)),
            ]
            .spacing(6)
            .wrap(),
        ]
        .spacing(5);
        if let Some(error) = &rename.error {
            body = body.push(text(error.clone()).size(11).color(p.text2));
        }
        if let Some(files) = &rename.files {
            body = body.push(
                text(format!("{} files will change", files.len()))
                    .size(11)
                    .color(p.text2),
            );
            for file in files {
                body = body.push(
                    text(format!("{}  ·  {} edits", file.path, file.edit_count))
                        .size(11)
                        .color(p.text),
                );
                for change in
                    crate::app::files::nav_rename::changed_lines(&file.original, &file.text)
                {
                    if let Some(before) = change.before {
                        body = body.push(text(format!("− {before}")).size(11).color(p.err));
                    }
                    if let Some(after) = change.after {
                        body = body.push(text(format!("+ {after}")).size(11).color(p.accent));
                    }
                }
            }
        }
        return Some(container(body).padding(8).width(Length::Fill).into());
    }
    if let Some(panel) = &state.nav_panel {
        let is_calls =
            panel.title.starts_with("Callers of ") || panel.title.starts_with("Calls made by ");
        let mut body = column![
            row![
                text(panel.title.clone()).size(13).color(p.text),
                iced::widget::Space::new().width(Length::Fill),
                close_button(p)
            ]
            .spacing(8),
            text(panel.note.clone()).size(11).color(p.text2),
        ]
        .spacing(4);
        if is_calls {
            body = body.push(
                row![
                    button(text("Incoming calls").size(12).color(p.text))
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, s| control(p, s, false))
                        .on_press(Msg::Files(FilesMsg::NavigationCalls(
                            dawsha_lsp::nav_extras::CallDirection::Incoming
                        ),)),
                    button(text("Outgoing calls").size(12).color(p.text))
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, s| control(p, s, false))
                        .on_press(Msg::Files(FilesMsg::NavigationCalls(
                            dawsha_lsp::nav_extras::CallDirection::Outgoing
                        ),)),
                ]
                .spacing(6)
                .wrap(),
            );
        }
        for item in &panel.rows {
            let label = if item.detail.is_empty() {
                item.label.clone()
            } else {
                format!("{}  {}", item.label, item.detail)
            };
            body = body.push(
                button(text(label).size(12).color(p.text))
                    .width(Length::Fill)
                    .padding(Padding::from([4.0, 8.0]))
                    .style(move |_, status| control(p, status, false))
                    .on_press(Msg::Files(FilesMsg::NavigationOpen(
                        item.hit.path.clone(),
                        item.hit.line,
                    ))),
            );
        }
        return Some(container(body).padding(8).width(Length::Fill).into());
    }
    state.nav_hover.as_ref().map(|(display, docs)| {
        let body = column![
            row![
                text(display.clone()).size(13).color(p.text),
                iced::widget::Space::new().width(Length::Fill),
                close_button(p)
            ]
            .spacing(8),
            text(docs.clone()).size(11).color(p.text2),
        ]
        .spacing(4);
        container(body).padding(8).width(Length::Fill).into()
    })
}

fn close_button(p: Palette) -> Element<'static, Msg> {
    button(text("×").size(12).color(p.text2))
        .padding(Padding::from([2.0, 7.0]))
        .style(move |_, status| control(p, status, false))
        .on_press(Msg::Files(FilesMsg::NavigationDismiss))
        .into()
}
