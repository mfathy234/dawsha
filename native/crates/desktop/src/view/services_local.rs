//! The Services layout's local commands: the ones saved for the folder, and the form that adds one. Removing one asks first.

use super::services_lists::{note, section};
use super::widgets::{bold, control, danger};
use crate::app::Msg;
use crate::services_ui::{Msg as ServicesMsg, ServicesState};
use crate::theme::Palette;
use dawsha_services::run_commands::RunCustomCommand;
use iced::widget::{button, column, row, text, text_input, Column};
use iced::{Element, Length, Padding};

/// The placeholder of the name field.
const NAME_HINT: &str = "Name";
/// The placeholder of the working folder field; a blank folder runs in the project.
const CWD_HINT: &str = "Working folder (blank for the project)";
/// The placeholder of the shell command field.
const SHELL_HINT: &str = "Shell command, such as npm run dev";

fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// The local commands of the folder with the form to add another.
pub(super) fn local_section(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let Some(found) = state.discovered.as_ref() else {
        return section(
            "Local commands",
            note("Choose a folder to save local commands for it.", p),
            p,
        );
    };
    let saved: Column<'_, Msg> = if found.local.is_empty() {
        note("No local commands saved for this project yet.", p)
    } else {
        found
            .local
            .iter()
            .fold(Column::new().spacing(4), |list, command| {
                list.push(local_row(command, p))
            })
    };
    let save = button(text("Save command").size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((!state.busy).then(|| act(ServicesMsg::SaveLocal)));
    let form = row![
        field(NAME_HINT, &state.draft.name, ServicesMsg::DraftName),
        field(CWD_HINT, &state.draft.cwd, ServicesMsg::DraftCwd),
        field(SHELL_HINT, &state.draft.shell, ServicesMsg::DraftShell),
        save,
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    section("Local commands", column![saved, form].spacing(10), p)
}

fn field<'a>(
    hint: &'a str,
    value: &'a str,
    on_input: fn(String) -> ServicesMsg,
) -> Element<'a, Msg> {
    text_input(hint, value)
        .on_input(move |typed| act(on_input(typed)))
        .size(12)
        .padding(Padding::from([5.0, 8.0]))
        .width(Length::Fill)
        .into()
}

fn local_row(command: &RunCustomCommand, p: Palette) -> Element<'static, Msg> {
    let remove = button(text("Remove").size(12))
        .padding(Padding::from([3.0, 9.0]))
        .style(move |_, status| danger(p, status))
        .on_press(act(ServicesMsg::AskRemoveLocal(command.id.clone())));
    row![
        text(command.name.clone())
            .size(12)
            .font(bold())
            .color(p.text)
            .width(Length::FillPortion(2)),
        text(command.shell_command.clone())
            .size(11)
            .color(p.text3)
            .width(Length::FillPortion(3)),
        remove,
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}
