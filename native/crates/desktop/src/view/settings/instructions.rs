//! Settings > Instructions: the project's instruction files and their editor.

use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Kind, Role};
use iced::widget::column;
use iced::Element;

pub(super) fn card<'a>(app: &'a App, p: Palette) -> Element<'a, Msg> {
    let look = ui::Look::new(p);
    let state = &app.instructions;
    let mut rows = column![ui::t(
        &look,
        Role::Secondary,
        "Project instruction files read by Claude Code and Codex CLI."
    )]
    .spacing(ui::tokens::SP2);
    if app.settings.folder.is_none() {
        rows = rows.push(ui::empty_line(
            &look,
            "Choose a project folder to manage its instruction files.",
        ));
    }
    for name in [
        crate::instruction_files::FileName::Claude,
        crate::instruction_files::FileName::Agents,
    ] {
        let label = name.as_str();
        let entry = state.entries.iter().find(|entry| entry.name == name);
        let status = entry.map_or_else(
            || {
                if state.loading {
                    "Checking…".into()
                } else {
                    "Not read yet".into()
                }
            },
            |entry| {
                entry.error.clone().unwrap_or_else(|| {
                    if entry.exists {
                        format!("{} bytes", entry.stamp.map_or(0, |stamp| stamp.size))
                    } else {
                        "Missing".into()
                    }
                })
            },
        );
        let can_edit = entry.is_none_or(|item| item.error.is_none());
        let mut actions: Vec<Element<'static, Msg>> = Vec::new();
        if can_edit {
            actions.push(
                ui::btn(
                    &look,
                    Kind::Default,
                    if entry.is_some_and(|item| item.exists) {
                        "Edit"
                    } else {
                        "Create"
                    },
                )
                .on_press(Msg::EditInstruction(name))
                .into(),
            );
        }
        if entry.is_some_and(|item| item.exists && item.error.is_none()) {
            actions.push(
                ui::btn(&look, Kind::Default, "Open file")
                    .on_press(Msg::OpenInstruction(name))
                    .into(),
            );
        }
        rows = rows.push(ui::setting_row_flush(
            &look,
            label,
            Some(status),
            iced::widget::Row::with_children(actions)
                .spacing(ui::tokens::SP2)
                .wrap(),
        ));
    }
    if let Some(name) = state.editing {
        rows = rows.push(ui::t(
            &look,
            Role::Label,
            format!("Editing {}", name.as_str()),
        ));
        rows = rows.push(ui::code_editor(
            &look,
            &state.editor,
            Msg::InstructionEdit,
            190.0,
        ));
        let mut actions: Vec<Element<'static, Msg>> = vec![
            ui::btn(&look, Kind::Primary, "Save")
                .on_press_maybe(
                    crate::instruction_files::is_dirty(state).then_some(Msg::SaveInstruction),
                )
                .into(),
            ui::btn(&look, Kind::Default, "Close")
                .on_press(Msg::AskDiscardInstruction)
                .into(),
        ];
        if let Some(message) = &state.conflict {
            rows = rows.push(ui::callout(
                &look,
                ui::Severity::Warning,
                message.clone(),
                None,
            ));
            actions.push(
                ui::btn(&look, Kind::Default, "Reload")
                    .on_press(Msg::ReloadInstruction)
                    .into(),
            );
            actions.push(
                ui::btn(&look, Kind::DangerQuiet, "Overwrite…")
                    .on_press(Msg::AskOverwriteInstruction)
                    .into(),
            );
        }
        rows = rows.push(
            iced::widget::Row::with_children(actions)
                .spacing(ui::tokens::SP2)
                .wrap(),
        );
    }
    if let Some(error) = &state.error {
        rows = rows.push(ui::error_block(
            &look,
            "Instruction file",
            error.clone(),
            None,
            vec![],
        ));
    }
    ui::card_headed(&look, "Project instructions", vec![], rows).into()
}
