//! The Files screen's Run and Debug configuration, breakpoint and inspection panel.

#[path = "files_debug_run.rs"]
mod run;

use crate::app::Msg;
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use dawsha_debug::model::DebugControl;
use iced::widget::{column, row};
use iced::Element;

/// Draws Run and Debug controls using the shared design system.
pub(super) fn panel<'a>(
    state: &'a FilesDebugState,
    active_file: Option<&str>,
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let mut body =
        column![ui::tc(&look, Role::PageTitle, Ink::Text, "Run & Debug")].spacing(ui::tokens::SP4);
    if state.loading {
        body = body.push(ui::loading(&look, "Detecting run configurations…"));
    }
    if let Some(error) = &state.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    for warning in &state.warnings {
        body = body.push(ui::callout(
            &look,
            ui::Severity::Warning,
            warning.clone(),
            None,
        ));
    }
    body = body.push(config_picker(state, &look));
    body = body.push(config_actions(state, &look));
    body = body.push(run::controls(state, p));
    body = body.push(run::prompts(state, p));
    if !state.toolchains.is_empty() {
        let mut rows = column![].spacing(ui::tokens::SP1);
        for toolchain in &state.toolchains {
            rows = rows.push(
                ui::list_row(&look, format!("{} {}", toolchain.label, toolchain.version)).trailing(
                    ui::chip(
                        &look,
                        if toolchain.installed {
                            ui::Tone::Accent
                        } else if toolchain.platform_supported {
                            ui::Tone::Muted
                        } else {
                            ui::Tone::Needs
                        },
                        if toolchain.installed {
                            "Installed"
                        } else if toolchain.platform_supported {
                            "Not installed"
                        } else {
                            "Unavailable"
                        },
                    ),
                ),
            );
        }
        body = body.push(ui::section(
            &look,
            "Debugger toolchains",
            None,
            ui::card(&look, rows),
        ));
    }
    if !state.apps.is_empty() {
        body = body.push(ui::section(
            &look,
            "Output",
            None,
            ui::card(
                &look,
                ui::tc(&look, Role::MonoSm, Ink::Text2, state.output.clone()),
            ),
        ));
    }
    body = body.push(config_form(state, &look));
    body = body.push(breakpoints(state, active_file, &look));
    body = body.push(call_stack(state, &look));
    if let Some(session) = &state.session {
        if session.state == dawsha_debug::model::SessionState::Paused {
            body = body.push(
                row![
                    control_button("Continue", DebugControl::Continue, &look),
                    control_button("Step over", DebugControl::StepOver, &look),
                    control_button("Step into", DebugControl::StepInto, &look),
                    control_button("Step out", DebugControl::StepOut, &look),
                    control_button("Stop", DebugControl::Stop, &look),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            );
        } else if session.state == dawsha_debug::model::SessionState::Running {
            body = body.push(control_button("Pause", DebugControl::Pause, &look));
        }
    }
    body = body.push(variables(state, &look));
    body = body.push(watch(state, &look));
    body = body.push(exceptions(state, &look));
    let content = ui::scroll(&look, body);
    if let Some((_, name)) = &state.removing {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "configuration",
                name,
                "is removed from .dawsha/run.json. The command it ran is not touched.",
                Msg::Files(FilesMsg::DebugConfirmRemove),
                Msg::Files(FilesMsg::DebugCancelRemove),
            ),
            Msg::Files(FilesMsg::DebugCancelRemove),
        );
    }
    if state.confirm_stop_all {
        let names = state
            .apps
            .iter()
            .filter(|app| {
                matches!(
                    app.status,
                    dawsha_debug::model::AppStatus::Building
                        | dawsha_debug::model::AppStatus::Starting
                        | dawsha_debug::model::AppStatus::Running
                        | dawsha_debug::model::AppStatus::Stopping
                )
            })
            .map(|app| app.name.clone())
            .collect::<Vec<_>>();
        return ui::modal(
            &look,
            content,
            ui::confirm_many(
                &look,
                ui::Verb::Stop,
                "running apps",
                &names,
                Msg::Files(FilesMsg::DebugConfirmStopAll(true)),
                Msg::Files(FilesMsg::DebugConfirmStopAll(false)),
            ),
            Msg::Files(FilesMsg::DebugConfirmStopAll(false)),
        );
    }
    if state.confirm_stop_owner {
        if let Some((port, Some(owner))) = &state.port_failure {
            let name = if owner.name.is_empty() {
                format!("process {}", owner.pid)
            } else {
                owner.name.clone()
            };
            return ui::modal(
                &look,
                content,
                ui::confirm(
                    &look,
                    ui::Verb::Stop,
                    "process",
                    &name,
                    &format!("is listening on port {port}. Stopping it ends that program and everything it started."),
                    Msg::Files(FilesMsg::DebugConfirmStopOwner(true)),
                    Msg::Files(FilesMsg::DebugConfirmStopOwner(false)),
                ),
                Msg::Files(FilesMsg::DebugConfirmStopOwner(false)),
            );
        }
    }
    content
}

fn config_picker<'a>(state: &'a FilesDebugState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    if state.configs.is_empty() {
        rows = rows.push(ui::empty_line(look, "Add a run configuration to start."));
    }
    for config in &state.configs {
        rows = rows.push(
            ui::list_row(look, config.name.clone())
                .secondary(format!("{} · {}", config.group, config.source))
                .selected(state.selected.as_deref() == Some(config.id.as_str()))
                .on_press(Msg::Files(FilesMsg::DebugSelect(config.id.clone()))),
        );
    }
    ui::section(look, "Configuration", None, rows)
}

fn config_actions(state: &FilesDebugState, look: &Look) -> Element<'static, Msg> {
    let remove = state
        .configs
        .iter()
        .find(|item| Some(&item.id) == state.selected.as_ref() && item.custom);
    let mut actions = row![
        ui::btn(look, Kind::Primary, "Add configuration")
            .size(Size::Sm)
            .on_press(Msg::Files(FilesMsg::DebugAdd)),
        ui::btn(look, Kind::Default, "Edit")
            .size(Size::Sm)
            .on_press(Msg::Files(FilesMsg::DebugEdit)),
        ui::btn(look, Kind::Default, "Detect again")
            .size(Size::Sm)
            .on_press(Msg::Files(FilesMsg::DebugRead)),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(config) = remove {
        actions = actions.push(
            ui::btn(look, Kind::DangerQuiet, "Remove")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugAskRemove(config.id.clone()))),
        );
    }
    actions.wrap().into()
}

fn config_form<'a>(state: &'a FilesDebugState, look: &Look) -> Element<'a, Msg> {
    if state.editing.is_none() && state.config_name.is_empty() {
        return column![].into();
    }
    let title = if state.editing.is_some() {
        "Edit configuration"
    } else {
        "Add configuration"
    };
    let fields = column![
        ui::field(look, "Name", state.config_name.clone())
            .label("Name")
            .on_input(|v| Msg::Files(FilesMsg::DebugConfigField("name", v))),
        ui::field(look, "Command", state.config_command.clone())
            .label("Command")
            .mono()
            .on_input(|v| Msg::Files(FilesMsg::DebugConfigField("command", v))),
        ui::field(look, "Working folder", state.config_cwd.clone())
            .label("Working folder")
            .mono()
            .on_input(|v| Msg::Files(FilesMsg::DebugConfigField("cwd", v))),
        ui::field(look, "Arguments", state.config_args.clone())
            .label("Arguments")
            .mono()
            .on_input(|v| Msg::Files(FilesMsg::DebugConfigField("args", v))),
        row![
            ui::btn(look, Kind::Default, "Cancel")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugConfigField(
                    "cancel",
                    String::new()
                ))),
            ui::btn(look, Kind::Primary, "Save changes")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugSave)),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    ]
    .spacing(ui::tokens::SP3);
    ui::card_headed(look, title, vec![], fields).into()
}

fn breakpoints<'a>(
    state: &'a FilesDebugState,
    active_file: Option<&str>,
    look: &Look,
) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    if state.breakpoints.is_empty() {
        rows = rows.push(ui::empty_line(look, "No breakpoints in this checkout."));
        if let Some(file) = active_file {
            rows = rows.push(
                ui::btn(look, Kind::Default, "Add breakpoint on line 1")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::DebugToggleBreakpoint(
                        file.to_owned(),
                        1,
                    ))),
            );
        }
    } else {
        for (file, points) in &state.breakpoints {
            for point in points {
                let file_for_toggle = file.clone();
                let line = point.line;
                let check = ui::check(look, format!("{file}:{line}"), point.enabled, move |_| {
                    Msg::Files(FilesMsg::DebugToggleBreakpoint(
                        file_for_toggle.clone(),
                        line,
                    ))
                });
                rows = rows.push(
                    row![
                        check,
                        ui::btn(look, Kind::DangerQuiet, "Remove")
                            .size(Size::Sm)
                            .on_press(Msg::Files(FilesMsg::DebugRemoveBreakpoint(
                                file.clone(),
                                point.line
                            )))
                    ]
                    .spacing(ui::tokens::SP2)
                    .wrap(),
                );
            }
        }
    }
    ui::section(look, "Breakpoints", None, rows)
}

fn call_stack<'a>(state: &'a FilesDebugState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    if state.stack.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            if state.session.is_some() {
                "Waiting for a pause."
            } else {
                "Start debugging to inspect a paused call stack."
            },
        ));
    }
    for (index, frame) in state.stack.iter().enumerate() {
        rows = rows.push(
            ui::list_row(look, frame.name.clone())
                .meta(format!(
                    "{}:{}",
                    frame.file.as_deref().unwrap_or(""),
                    frame.line
                ))
                .on_press(Msg::Files(FilesMsg::DebugFrame(index))),
        );
    }
    ui::section(look, "Call stack", None, rows)
}

fn variables<'a>(state: &'a FilesDebugState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    for (scope, variables) in &state.scopes {
        let load = ui::btn(look, Kind::Ghost, "Load")
            .on_press(Msg::Files(FilesMsg::DebugScope(scope.reference)))
            .into();
        rows = rows.push(ui::group_header(look, scope.name.clone(), vec![load]));
        for variable in variables {
            let label = variable.type_name.as_ref().map_or_else(
                || format!("{}: {}", variable.name, variable.value),
                |kind| format!("{}: {} ({kind})", variable.name, variable.value),
            );
            let message = (variable.reference > 0)
                .then_some(Msg::Files(FilesMsg::DebugExpand(variable.reference)));
            let item: Element<'a, Msg> = if let Some(message) = message {
                ui::list_row(look, label).on_press(message).into()
            } else {
                ui::list_row(look, label).into()
            };
            rows = rows.push(item);
        }
    }
    for (reference, expanded) in &state.expanded {
        rows = rows.push(ui::group_header(
            look,
            format!("Expanded {reference}"),
            vec![],
        ));
        for variable in expanded {
            rows = rows
                .push(ui::list_row(look, format!("{}: {}", variable.name, variable.value)).light());
        }
    }
    ui::section(look, "Variables", None, rows)
}

fn watch<'a>(state: &'a FilesDebugState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![
        ui::field(look, "Add expression", state.watch_text.clone())
            .mono()
            .on_input(|value| Msg::Files(FilesMsg::DebugWatchText(value))),
        ui::btn(look, Kind::Default, "Evaluate")
            .size(Size::Sm)
            .on_press(Msg::Files(FilesMsg::DebugEvaluate)),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(result) = &state.watch_result {
        rows = rows.push(ui::tc(look, Role::Body, Ink::Text2, result.clone()));
    }
    ui::section(look, "Watch", None, rows)
}

fn exceptions(state: &FilesDebugState, look: &Look) -> Element<'static, Msg> {
    let filters = if state.exceptions.is_empty() {
        dawsha_debug::model::default_exception_filters()
    } else {
        state.exceptions.clone()
    };
    let mut rows = column![].spacing(ui::tokens::SP1);
    for filter in filters {
        let id = filter.id.clone();
        rows = rows.push(ui::check(look, filter.label, filter.enabled, move |_| {
            Msg::Files(FilesMsg::DebugException(id.clone()))
        }));
    }
    ui::section(look, "Exceptions", None, rows)
}

fn control_button(label: &'static str, action: DebugControl, look: &Look) -> Element<'static, Msg> {
    let icon = match action {
        DebugControl::Continue => ui::icons::PLAY,
        DebugControl::Pause => ui::icons::PAUSE,
        DebugControl::StepOver | DebugControl::StepInto | DebugControl::StepOut => {
            ui::icons::SKIP_FORWARD
        }
        DebugControl::Stop => ui::icons::CLOSE,
        _ => ui::icons::PLAY,
    };
    ui::icon_btn(
        look,
        icon,
        label,
        ui::IconSize::Md,
        false,
        Some(Msg::Files(FilesMsg::DebugControl(action))),
    )
}
