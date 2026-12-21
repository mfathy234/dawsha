//! The Services local-command list and form, built from design system rows, fields and buttons.

use super::services_lists::{note, section};
use crate::app::Msg;
use crate::services_ui::{Msg as ServicesMsg, ServicesState};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Kind, Look};
use dawsha_services::run_commands::RunCustomCommand;
use iced::widget::{column, row, Column};
use iced::{Element, Length};

const NAME_HINT: &str = "Name";
const CWD_HINT: &str = "Working folder (blank for the project)";
const SHELL_HINT: &str = "Shell command, such as npm run dev";
fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// The saved local commands and form for adding another command.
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
            .fold(Column::new().spacing(ui::tokens::SP1), |list, command| {
                list.push(local_row(command, p))
            })
    };
    let look = Look::new(p);
    let form = row![
        field(NAME_HINT, &state.draft.name, ServicesMsg::DraftName, &look),
        field(CWD_HINT, &state.draft.cwd, ServicesMsg::DraftCwd, &look),
        field(
            SHELL_HINT,
            &state.draft.shell,
            ServicesMsg::DraftShell,
            &look
        ),
        ui::btn(&look, Kind::Primary, "Save command")
            .on_press_maybe((!state.busy).then_some(act(ServicesMsg::SaveLocal))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .wrap();
    section(
        "Local commands",
        column![saved, form].spacing(ui::tokens::SP3),
        p,
    )
}

fn field<'a>(
    hint: &'a str,
    value: &str,
    on_input: fn(String) -> ServicesMsg,
    look: &Look,
) -> Element<'a, Msg> {
    ui::field(look, hint, value)
        .mono()
        .on_input(move |typed| act(on_input(typed)))
        .width(Length::Fill)
        .into()
}

fn local_row(command: &RunCustomCommand, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    ui::list_row(&look, command.name.clone())
        .secondary(command.shell_command.clone())
        .trailing(ui::icon_btn(
            &look,
            ui::icons::CLOSE,
            "Remove command",
            IconSize::Sm,
            false,
            Some(act(ServicesMsg::AskRemoveLocal(command.id.clone()))),
        ))
        .into()
}
