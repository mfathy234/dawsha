//! The bar of the Run commands panel: the command picker, what runs it and how the commands are found.

use super::services::{act, view_act};
use crate::app::{App, Msg};
use crate::services_ui::Msg as ServicesMsg;
use crate::services_view::ViewMsg;
use crate::ui::{self, Choice, Kind, Look, Role, Size};
use dawsha_services::run_processes::RunSnapshot;
use iced::widget::column;
use iced::{Element, Length};

fn tool<'a>(look: &Look, label: &'static str, message: Option<Msg>) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, label)
        .size(Size::Sm)
        .on_press_maybe(message)
        .into()
}

const PICKER: f32 = 220.0;
const MANAGER: f32 = 200.0;

pub(super) fn toolbar<'a>(
    app: &'a App,
    look: Look,
    run: Option<&'a RunSnapshot>,
) -> Element<'a, Msg> {
    iced::widget::responsive(move |size| toolbar_at(app, look, run, size.width))
        .height(Length::Shrink)
        .into()
}

/// The command and what runs it, then how the commands are found: one line when it fits, else two.
fn toolbar_at<'a>(
    app: &'a App,
    look: Look,
    run: Option<&'a RunSnapshot>,
    width: f32,
) -> Element<'a, Msg> {
    let state = &app.services;
    let commands = state
        .discovered
        .as_ref()
        .map_or(&[][..], |found| found.commands.as_slice());
    let mut choices: Vec<Choice> = commands
        .iter()
        .map(|command| {
            Choice::new(
                command.id.clone(),
                ui::fit_width(&command.name, PICKER - 50.0, Role::Body, None),
            )
        })
        .collect();
    let chosen = state
        .selected
        .as_deref()
        .filter(|id| commands.iter().any(|command| command.id == *id))
        .unwrap_or_default();
    if chosen.is_empty() {
        let words = if commands.is_empty() {
            "No commands"
        } else {
            "Choose a command"
        };
        choices.insert(0, Choice::new("", words));
    }
    let picker = ui::select_field(&look, choices, chosen, PICKER, |id| {
        act(ServicesMsg::Select(id))
    });
    let command = state.selected_command();
    let ready = command.is_some() && !state.busy && !state.discovering;
    let active = run.filter(|run| run.status.is_active());
    let managers = [
        ("", "Detect package manager"),
        ("npm", "npm"),
        ("pnpm", "pnpm"),
        ("yarn", "yarn"),
        ("bun", "bun"),
    ];
    let manager = ui::select_field(
        &look,
        managers
            .iter()
            .map(|(value, label)| Choice::new(*value, *label))
            .collect(),
        &state.view.manager,
        MANAGER,
        |value| view_act(ViewMsg::Manager(value)),
    );
    let has_folder = state.folder.is_some();
    let dependencies = state
        .discovered
        .as_ref()
        .is_some_and(|found| !found.projects.is_empty());
    let line = || {
        iced::widget::Row::new()
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
    };
    let first = line()
        .push(picker)
        .push(tool(
            &look,
            "Run",
            command
                .filter(|_| ready)
                .map(|command| act(ServicesMsg::Start(command.id.clone()))),
        ))
        .push(tool(
            &look,
            "Restart",
            run.filter(|_| !state.busy)
                .map(|run| act(ServicesMsg::Restart(run.command_id.clone()))),
        ))
        .push(tool(
            &look,
            "Stop",
            active
                .filter(|_| !state.busy)
                .map(|run| act(ServicesMsg::Stop(run.id.clone()))),
        ))
        .push(tool(
            &look,
            "Edit command",
            ready.then(|| view_act(ViewMsg::EditCommand)),
        ))
        .push(tool(
            &look,
            "Add command",
            has_folder.then(|| view_act(ViewMsg::AddCommand)),
        ));
    let rest = |mut bar: iced::widget::Row<'a, Msg>| {
        bar = bar.push(tool(
            &look,
            "Choose solution/project",
            has_folder.then(|| act(ServicesMsg::ChooseConfig)),
        ));
        bar = bar.push(manager);
        if dependencies {
            bar = bar.push(tool(
                &look,
                "Dependencies",
                Some(view_act(ViewMsg::ToggleDeps)),
            ));
        }
        bar
    };
    let mut labels = vec![
        "Run",
        "Restart",
        "Stop",
        "Edit command",
        "Add command",
        "Choose solution/project",
    ];
    if dependencies {
        labels.push("Dependencies");
    }
    let needed = PICKER
        + MANAGER
        + labels
            .iter()
            .map(|label| {
                ui::text_width(label, Role::Label, None) + 2.0 * ui::tokens::SP3 + ui::tokens::SP2
            })
            .sum::<f32>()
        + ui::tokens::SP2;
    if needed <= width {
        rest(first).into()
    } else {
        column![first.wrap(), rest(line()).wrap()]
            .spacing(ui::tokens::SP2)
            .into()
    }
}
