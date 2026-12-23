//! Settings > Instructions: the project's instruction files and their editor.

use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Kind, Role};
use crate::view::stops::Stops;
use iced::widget::column;
use iced::Element;

const EDITOR: &str = "instruction-editor";

pub(super) fn card<'a>(app: &'a App, p: Palette, stops: &Stops) -> Element<'a, Msg> {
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
        let mut action = |label: &'static str, press: Msg| {
            let button = ui::btn(&look, Kind::Default, label).on_press(press.clone());
            actions.push(stops.stop(&look, button, Some(press)));
        };
        if can_edit {
            let label = if entry.is_some_and(|item| item.exists) {
                "Edit"
            } else {
                "Create"
            };
            action(label, Msg::EditInstruction(name));
        }
        if entry.is_some_and(|item| item.exists && item.error.is_none()) {
            action("Open file", Msg::OpenInstruction(name));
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
        let editor =
            ui::code_editor_with_id(&look, &state.editor, EDITOR, Msg::InstructionEdit, 190.0);
        rows = rows.push(stops.stop(
            &look,
            editor,
            Some(Msg::SettingsScreen(SettingsMsg::FocusId(EDITOR))),
        ));
        let mut actions: Vec<Element<'static, Msg>> = Vec::new();
        let save = crate::instruction_files::is_dirty(state).then_some(Msg::SaveInstruction);
        let button = ui::btn(&look, Kind::Primary, "Save").on_press_maybe(save.clone());
        actions.push(stops.stop(&look, button, save));
        let mut action = |kind: Kind, label: &'static str, press: Msg| {
            let button = ui::btn(&look, kind, label).on_press(press.clone());
            actions.push(stops.stop(&look, button, Some(press)));
        };
        action(Kind::Default, "Close", Msg::AskDiscardInstruction);
        if let Some(message) = &state.conflict {
            rows = rows.push(ui::callout(
                &look,
                ui::Severity::Warning,
                message.clone(),
                None,
            ));
            action(Kind::Default, "Reload", Msg::ReloadInstruction);
            action(
                Kind::DangerQuiet,
                "Overwrite…",
                Msg::AskOverwriteInstruction,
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
