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
    if state.stale_callers_request.is_some() {
        return Some(
            ui::card(
                &look,
                row![
                    ui::t(
                        &look,
                        Role::CardTitle,
                        "Looking for callers the agent did not update"
                    ),
                    Space::new().width(Length::Fill),
                    ui::btn(&look, Kind::Default, "Dismiss")
                        .on_press(Msg::Files(FilesMsg::StaleCallersCancel)),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            )
            .width(Length::Fill)
            .into(),
        );
    }
    if let Some(report) = &state.stale_callers {
        let mut body = column![row![
            ui::t(
                &look,
                Role::CardTitle,
                "Callers and implementations not updated"
            ),
            Space::new().width(Length::Fill),
            ui::icon_btn(
                &look,
                ui::icons::CLOSE_SMALL,
                "Dismiss stale callers",
                IconSize::Sm,
                false,
                Some(Msg::Files(FilesMsg::StaleCallersCancel)),
            ),
        ]
        .align_y(iced::Alignment::Center),]
        .spacing(ui::tokens::SP2);
        if report.stopped_early {
            let note = match report.reason {
                Some(dawsha_lsp::stale_callers::StaleReason::Timeout) => format!(
                    "Stopped after {} changed symbols because it took too long. There may be more.",
                    report.scanned
                ),
                Some(dawsha_lsp::stale_callers::StaleReason::SymbolCap) => format!(
                    "Looked at the first {} changed symbols. There may be more.",
                    report.scanned
                ),
                None => String::new(),
            };
            body = body.push(ui::tc(&look, Role::Secondary, Ink::Text2, note));
        }
        if report.symbols.is_empty() {
            body = body.push(ui::empty_line(
                &look,
                "The agents have not left any callers behind.",
            ));
        }
        for symbol in &report.symbols {
            body = body.push(ui::group_header(
                &look,
                symbol.symbol.preview.clone(),
                Vec::new(),
            ));
            if symbol.engine == "name" {
                body = body.push(ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Text2,
                    "Best guesses by name",
                ));
            }
            for (label, hits) in [
                ("Caller", symbol.references.as_slice()),
                ("Implementation", symbol.implementations.as_slice()),
            ] {
                for hit in hits {
                    body = body.push(
                        ui::list_row(&look, format!("{label} · {}:{}", hit.path, hit.line))
                            .meta(hit.preview.clone())
                            .on_press(Msg::Files(FilesMsg::StaleCallersOpen(
                                hit.path.clone(),
                                hit.line,
                            ))),
                    );
                }
            }
        }
        return Some(
            ui::card(&look, ui::scroll(&look, body))
                .width(Length::Fill)
                .into(),
        );
    }
    if state.nav_request_id.is_some() {
        return Some(
            ui::card(
                &look,
                row![
                    ui::t(&look, Role::CardTitle, "Looking up code navigation results"),
                    Space::new().width(Length::Fill),
                    ui::btn(&look, Kind::Default, "Cancel")
                        .on_press(Msg::Files(FilesMsg::NavigationCancel)),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            )
            .width(Length::Fill)
            .into(),
        );
    }
    if let Some(rename) = &state.nav_rename {
        let mut body = column![
            ui::t(
                &look,
                Role::CardTitle,
                format!("Rename {}", rename.old_name)
            ),
            ui::field(&look, "New name", &rename.new_name)
                .on_input(|value| Msg::Files(FilesMsg::NavigationRenameName(value))),
            row![
                ui::btn(&look, Kind::Default, "Preview")
                    .on_press(Msg::Files(FilesMsg::NavigationRenamePreview)),
                ui::btn(&look, Kind::Default, "Apply")
                    .on_press(Msg::Files(FilesMsg::NavigationRenameApply)),
                ui::btn(&look, Kind::Ghost, "Cancel")
                    .on_press(Msg::Files(FilesMsg::NavigationRenameCancel)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        ]
        .spacing(ui::tokens::SP3);
        if let Some(error) = &rename.error {
            body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
        }
        if let Some(files) = &rename.files {
            body = body.push(ui::t(
                &look,
                Role::Secondary,
                format!("{} files will change", files.len()),
            ));
            for file in files {
                body = body.push(
                    ui::list_row(&look, file.path.clone())
                        .meta(format!("{} edits", file.edit_count)),
                );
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
