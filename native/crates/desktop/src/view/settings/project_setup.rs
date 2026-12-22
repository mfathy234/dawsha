//! Settings > Project setup: the files a new worktree gets and the command it runs.

use crate::app::{App, Msg};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, row};
use iced::Element;

const SETUP_LIMIT: usize = 8000;

pub(super) fn card<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let setup_folder = app.settings.folder.as_deref();
    let mut suggestions = row![].spacing(ui::tokens::SP2);
    for choice in &app.setup_commands {
        suggestions = suggestions.push(
            ui::btn(&look, Kind::Default, choice.command.clone())
                .size(ui::Size::Sm)
                .on_press(Msg::SetupCommandSuggestion(choice.command.clone())),
        );
    }
    let note = (!app.setup_note.is_empty())
        .then(|| ui::t(&look, Role::Secondary, app.setup_note.as_str()));
    let suggestions = (!app.setup_commands.is_empty()).then(|| suggestions.wrap());
    let too_long =
        (app.setup_command_editor.text().trim_end().chars().count() > SETUP_LIMIT).then(|| {
            ui::t(
                &look,
                Role::Secondary,
                "Setup command must be 8,000 characters or fewer.",
            )
        });
    let mut body = column![ui::t(&look, Role::Secondary, "New worktrees get their own copies of your local files. Setup runs in the session terminal before the agent starts.")]
        .spacing(ui::tokens::SP3);
    if let Some(note) = note {
        body = body.push(note);
    }
    body = body
        .push(ui::code_editor(&look, &app.setup_patterns_editor, Msg::SetupPatternsEdit, 112.0))
        .push(ui::t(&look, Role::Secondary, "Saved in .worktreeinclude in the main checkout. Use .gitignore patterns, # comments and ! exclusions. Only ignored files inside the repository are copied, up to 50 MB."))
        .push(
            ui::btn(&look, Kind::Default, "Save local files")
                .on_press_maybe(setup_folder.map(|_| Msg::SaveWorktreeInclude)),
        )
        .push(ui::t(&look, Role::Label, "Setup command"))
        .push(ui::code_editor(&look, &app.setup_command_editor, Msg::SetupCommandEdit, 112.0));
    if let Some(suggestions) = suggestions {
        body = body.push(suggestions);
    }
    body = body.push(ui::t(&look, Role::Secondary, if setup_folder.is_some() {
        "Type your commands, one per line. Commands run in Command Prompt. Clear this field to skip setup. This choice stays in Dawsha for this project."
    } else {
        "Choose a project folder to set its setup command."
    }));
    if let Some(too_long) = too_long {
        body = body.push(too_long);
    }
    body = body.push(
        ui::btn(&look, Kind::Default, "Save setup")
            .on_press_maybe(setup_folder.map(|_| Msg::SaveSetupCommand)),
    );
    ui::card_headed(&look, "Worktree setup", vec![], body).into()
}
