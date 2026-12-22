//! The Run commands panel under the header: the command picker and its actions, the form behind
//! "Add command", the run's output and the dependency check.

use super::services::{act, view_act};
use crate::app::{App, Msg};
use crate::services_ui::{self as service, Msg as ServicesMsg, ServicesState};
use crate::services_view::ViewMsg;
use crate::ui::{self, Choice, Ink, Kind, Look, Role, Size};
use dawsha_services::run_processes::{RunSnapshot, RunStatus};
use iced::widget::{column, container, row, text, Column};
use iced::{Element, Length};

/// The rows of package updates listed at once.
const PACKAGE_ROWS: usize = 200;

/// The panel, never taller than `height`.
pub(super) fn run_panel<'a>(app: &'a App, look: Look, height: f32) -> Element<'a, Msg> {
    let state = &app.services;
    let folder = state
        .discovered
        .as_ref()
        .map_or("", |found| found.folder.as_str());
    let command = state.selected_command();
    let run = current_run(state, folder);
    let mut panel = column![toolbar(app, look, run)].spacing(ui::tokens::SP2);
    if let Some(command) = command {
        panel = panel.push(ui::t(&look, Role::Mono, command.display.as_str()));
    }
    if let Some(found) = &state.discovered {
        let cwd = match command {
            Some(command) if command.cwd != "." => {
                format!("Working directory: {} / {}", found.folder, command.cwd)
            }
            _ => format!("Working directory: {}", found.folder),
        };
        panel = panel.push(muted(&look, cwd));
    }
    if let Some(command) = command {
        panel = panel.push(muted(
            &look,
            if command.source == "Local override" {
                "Saved locally for this checkout".to_string()
            } else {
                format!("Detected from {}", command.source)
            },
        ));
    }
    if let Some(message) = message(state) {
        panel = panel.push(muted(&look, message));
    }
    if state.view.editing.is_some() {
        panel = panel.push(editor(state, look));
    }
    let (status, ink) = match run {
        Some(run) => {
            let exit = run
                .exit_code
                .map_or(String::new(), |code| format!(" · exit {code}"));
            (
                format!("{}{exit} · {}", service::status_word(run.status), run.cwd),
                match run.status {
                    RunStatus::Failed => Ink::Danger,
                    RunStatus::Running => Ink::Working,
                    _ => Ink::Text2,
                },
            )
        }
        None => ("No runs yet".to_string(), Ink::Text2),
    };
    panel = panel.push(ui::tc(&look, Role::Body, ink, status));
    let output = run.map_or("", |run| run.output.as_str());
    let log = ui::scroll_fit(
        &look,
        container(
            ui::t(&look, Role::MonoSm, tail(output))
                .wrapping(text::Wrapping::WordOrGlyph)
                .width(Length::Fill),
        )
        .padding(ui::tokens::SP2),
        240.0,
    );
    panel = panel.push(ui::card::region(look.p.well, log).width(Length::Fill));
    if state.view.deps_open {
        panel = panel.push(dependencies(state, look));
    }
    let body = ui::scroll_fit(&look, container(panel).padding(ui::tokens::SP3), height);
    column![
        ui::card::region(look.p.chrome, body).width(Length::Fill),
        ui::seam(&look)
    ]
    .width(Length::Fill)
    .into()
}

/// The last lines of a run's output, so a long run does not slow every frame.
fn tail(output: &str) -> &str {
    let start = output
        .rmatch_indices('\n')
        .nth(200)
        .map_or(0, |(at, _)| at + 1);
    &output[start..]
}

fn muted<'a>(look: &Look, words: String) -> Element<'a, Msg> {
    ui::tc(look, Role::Body, Ink::Text2, words).into()
}

/// The newest run of the chosen command, else the newest of this checkout.
fn current_run<'a>(state: &'a ServicesState, folder: &str) -> Option<&'a RunSnapshot> {
    state
        .selected
        .as_deref()
        .and_then(|id| service::latest_run(&state.runs, folder, id))
        .or_else(|| state.runs.iter().rev().find(|run| run.folder == folder))
}

fn message(state: &ServicesState) -> Option<String> {
    if state.discovering {
        return Some("Finding run commands…".to_string());
    }
    if let Some(error) = &state.error {
        return Some(error.clone());
    }
    let found = state.discovered.as_ref()?;
    let mut lines = Vec::new();
    if found.commands.is_empty() {
        lines.push("No run commands found. Add command or choose solution/project.".to_string());
    }
    lines.extend(found.warnings.iter().cloned());
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn tool<'a>(look: &Look, label: &'static str, message: Option<Msg>) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, label)
        .size(Size::Sm)
        .on_press_maybe(message)
        .into()
}

fn toolbar<'a>(app: &'a App, look: Look, run: Option<&'a RunSnapshot>) -> Element<'a, Msg> {
    let state = &app.services;
    let commands = state
        .discovered
        .as_ref()
        .map_or(&[][..], |found| found.commands.as_slice());
    let picker = ui::select_field(
        &look,
        commands
            .iter()
            .map(|command| {
                Choice::new(
                    command.id.clone(),
                    ui::fit_width(&command.name, 190.0, Role::Body, None),
                )
            })
            .collect(),
        state.selected.as_deref().unwrap_or_default(),
        240.0,
        |id| act(ServicesMsg::Select(id)),
    );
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
        200.0,
        |value| view_act(ViewMsg::Manager(value)),
    );
    let has_folder = state.folder.is_some();
    let mut bar = row![picker]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    bar = bar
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
        ))
        .push(tool(
            &look,
            "Choose solution/project",
            has_folder.then(|| act(ServicesMsg::ChooseConfig)),
        ))
        .push(tool(
            &look,
            "Refresh",
            has_folder.then(|| view_act(ViewMsg::RefreshRuns)),
        ))
        .push(manager);
    if state
        .discovered
        .as_ref()
        .is_some_and(|found| !found.projects.is_empty())
    {
        bar = bar.push(tool(
            &look,
            "Dependencies",
            Some(view_act(ViewMsg::ToggleDeps)),
        ));
    }
    bar.wrap().into()
}

fn editor<'a>(state: &'a ServicesState, look: Look) -> Element<'a, Msg> {
    let input = |label: &'static str, value: &str, to: fn(String) -> ServicesMsg| {
        ui::field(&look, "", value)
            .label(label)
            .mono()
            .on_input(move |typed| act(to(typed)))
    };
    let saved = state.view.editing.as_deref().filter(|id| {
        state
            .discovered
            .as_ref()
            .is_some_and(|found| found.local.iter().any(|command| command.id == *id))
    });
    let mut actions = row![
        ui::btn(&look, Kind::Primary, "Save")
            .size(Size::Sm)
            .on_press_maybe((!state.busy).then(|| act(ServicesMsg::SaveLocal))),
        ui::btn(&look, Kind::Default, "Cancel")
            .size(Size::Sm)
            .on_press(view_act(ViewMsg::CancelEdit)),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(id) = saved {
        actions = actions.push(
            ui::btn(&look, Kind::DangerQuiet, "Remove local override")
                .size(Size::Sm)
                .on_press(act(ServicesMsg::AskRemoveLocal(id.to_string()))),
        );
    }
    column![
        row![
            input("Command name", &state.draft.name, ServicesMsg::DraftName),
            input("Working directory", &state.draft.cwd, ServicesMsg::DraftCwd),
        ]
        .spacing(ui::tokens::SP2),
        input("Command", &state.draft.shell, ServicesMsg::DraftShell),
        muted(
            &look,
            "Saved edits run as your shell command. Use a working directory relative to this checkout."
                .to_string()
        ),
        actions,
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

/// Outdated packages, checked on request; updates ask first.
fn dependencies<'a>(state: &'a ServicesState, look: Look) -> Element<'a, Msg> {
    let Some(project) = state
        .discovered
        .as_ref()
        .and_then(|found| found.projects.first())
    else {
        return muted(
            &look,
            "No package.json, .NET project or requirements.txt in this project.".to_string(),
        );
    };
    let check = ui::btn(
        &look,
        Kind::Default,
        if state.deps_busy {
            "Checking…"
        } else {
            "Check for updates"
        },
    )
    .size(Size::Sm)
    .on_press_maybe((!state.deps_busy).then(|| act(ServicesMsg::CheckPackages)));
    let head = row![
        ui::t(&look, Role::CardTitle, project.label.clone()).width(Length::Fill),
        check
    ]
    .align_y(iced::Alignment::Center);
    let mut list = Column::new().push(head).spacing(ui::tokens::SP1);
    list = match (&state.deps, &state.deps_error) {
        (_, Some(error)) => list.push(muted(&look, error.clone())),
        (None, None) => list.push(muted(
            &look,
            "Nothing runs until you press Check for updates.".to_string(),
        )),
        (Some(checked), None) if checked.packages.is_empty() => {
            list.push(muted(&look, "Everything is up to date.".to_string()))
        }
        (Some(checked), None) => {
            for package in checked.packages.iter().take(PACKAGE_ROWS) {
                let from = package.current.as_deref().unwrap_or("—");
                let picked = state.picked.iter().any(|item| item == &package.name);
                list = list.push(
                    ui::list_row(&look, package.name.clone())
                        .secondary(format!(
                            "{from} → {} · {}",
                            package.latest,
                            service::bump_label(package.change)
                        ))
                        .trailing(ui::icon_btn(
                            &look,
                            if picked {
                                ui::icons::CHECK
                            } else {
                                ui::icons::PLUS
                            },
                            if picked { "Picked" } else { "Pick" },
                            ui::IconSize::Sm,
                            picked,
                            Some(act(ServicesMsg::TogglePackage(package.name.clone()))),
                        )),
                );
            }
            let count = state.picked.len();
            let label = match count {
                0 => "Update selected".to_string(),
                1 => "Update 1 package".to_string(),
                _ => format!("Update {count} packages"),
            };
            let enabled = !state.busy && !state.deps_busy && count > 0;
            list.push(
                ui::btn(&look, Kind::Primary, label)
                    .size(Size::Sm)
                    .on_press_maybe(enabled.then(|| act(ServicesMsg::AskUpdate))),
            )
        }
    };
    list.into()
}
