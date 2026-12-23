//! The Files editor's hover card and clickable code navigation results.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

/// Draws the current hover card or navigation result list above the editor.
pub(super) fn overlay(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    if state.nav_lookup_visible {
        return Some(ui::callout(
            &look,
            ui::Severity::Info,
            "Looking up code navigation results",
            Some(
                ui::btn(&look, Kind::Default, "Cancel")
                    .on_press(Msg::Files(FilesMsg::NavigationCancel))
                    .into(),
            ),
        ));
    }
    if let Some(rename) = &state.nav_rename {
        let edit = |label, message: FilesMsg| {
            ui::btn(&look, Kind::Default, label).on_press(Msg::Files(message))
        };
        let apply = ui::btn(&look, Kind::Primary, "Apply")
            .on_press(Msg::Files(FilesMsg::NavigationRenameApply));
        let cancel = ui::btn(&look, Kind::Ghost, "Cancel")
            .on_press(Msg::Files(FilesMsg::NavigationRenameCancel));
        let mut body = column![].spacing(ui::tokens::SP3);
        body = match &rename.title {
            Some(title) => body
                .push(ui::t(&look, Role::CardTitle, title.clone()))
                .push(row![apply, cancel].spacing(ui::tokens::SP2)),
            None => body
                .push(ui::t(
                    &look,
                    Role::CardTitle,
                    format!("Rename {}", rename.old_name),
                ))
                .push(
                    ui::field(&look, "New name", &rename.new_name)
                        .on_input(|value| Msg::Files(FilesMsg::NavigationRenameName(value))),
                )
                .push(
                    row![
                        edit("Preview", FilesMsg::NavigationRenamePreview),
                        apply,
                        cancel
                    ]
                    .spacing(ui::tokens::SP2),
                ),
        };
        if let Some(error) = &rename.error {
            body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
        }
        if let Some(files) = &rename.files {
            body = body.push(ui::t(
                &look,
                Role::Secondary,
                match files.len() {
                    1 => "1 file will change".to_string(),
                    count => format!("{count} files will change"),
                },
            ));
            for file in files {
                body = body.push(ui::list_row(&look, file.path.clone()).meta(
                    match file.edit_count {
                        1 => "1 edit".to_string(),
                        count => format!("{count} edits"),
                    },
                ));
                for change in
                    crate::app::files::nav_rename::changed_lines(&file.original, &file.text)
                {
                    if let Some(before) = change.before {
                        body = body.push(ui::tc(
                            &look,
                            Role::MonoSm,
                            Ink::Danger,
                            format!("− {before}"),
                        ));
                    }
                    if let Some(after) = change.after {
                        body = body.push(ui::tc(
                            &look,
                            Role::MonoSm,
                            Ink::Accent,
                            format!("+ {after}"),
                        ));
                    }
                }
            }
        }
        let body =
            iced::widget::container(ui::scroll_sized(&look, body, Length::Fill, Length::Shrink))
                .max_height(420.0);
        return Some(ui::card(&look, body).width(Length::Fill).into());
    }
    if let Some(panel) = &state.nav_panel {
        let is_calls =
            panel.title.starts_with("Callers of ") || panel.title.starts_with("Calls made by ");
        let mut body = column![
            row![
                ui::t(&look, Role::CardTitle, panel.title.clone()),
                Space::new().width(Length::Fill),
                close_button(&look),
            ]
            .align_y(iced::Alignment::Center),
            ui::t(&look, Role::Secondary, panel.note.clone()),
        ]
        .spacing(ui::tokens::SP2);
        if is_calls {
            body = body.push(
                row![
                    ui::btn(&look, Kind::Default, "Incoming calls").on_press(Msg::Files(
                        FilesMsg::NavigationCalls(dawsha_lsp::nav_extras::CallDirection::Incoming)
                    )),
                    ui::btn(&look, Kind::Default, "Outgoing calls").on_press(Msg::Files(
                        FilesMsg::NavigationCalls(dawsha_lsp::nav_extras::CallDirection::Outgoing)
                    )),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            );
        }
        for item in &panel.rows {
            let label = if item.detail.is_empty() {
                item.label.clone()
            } else {
                format!("{}  {}", item.label, item.detail)
            };
            body = body.push(ui::list_row(&look, label).on_press(Msg::Files(
                FilesMsg::NavigationOpen(item.hit.path.clone(), item.hit.line),
            )));
        }
        return Some(ui::card(&look, body).width(Length::Fill).into());
    }
    state.nav_hover.as_ref().map(|(display, docs)| {
        ui::card(
            &look,
            column![
                row![
                    ui::t(&look, Role::CardTitle, display.clone()),
                    Space::new().width(Length::Fill),
                    close_button(&look)
                ]
                .align_y(iced::Alignment::Center),
                ui::t(&look, Role::Secondary, docs.clone()),
            ]
            .spacing(ui::tokens::SP2),
        )
        .width(Length::Fill)
        .into()
    })
}

fn close_button(look: &Look) -> Element<'static, Msg> {
    ui::icon_btn(
        look,
        ui::icons::CLOSE_SMALL,
        "Dismiss navigation",
        IconSize::Sm,
        false,
        Some(Msg::Files(FilesMsg::NavigationDismiss)),
    )
}
