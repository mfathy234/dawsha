//! The Files screen's Run and Debug configuration, breakpoint and inspection panel.

#[path = "files_debug_run.rs"]
mod run;

use super::widgets::{control, danger, primary};
use crate::app::Msg;
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::theme::{Palette, RADIUS_CONTROL};
use dawsha_debug::model::DebugControl;
use iced::widget::{button, checkbox, column, container, row, scrollable, text, TextInput};
use iced::{Background, Border, Element, Length, Padding};

/// Draws Run and Debug controls using the current native palette.
pub(super) fn panel<'a>(
    state: &'a FilesDebugState,
    active_file: Option<&str>,
    p: Palette,
) -> Element<'a, Msg> {
    let mut body = column![text("Run & Debug").size(18).color(p.text)].spacing(10);
    if state.loading {
        body = body.push(
            text("Detecting run configurations…")
                .size(13)
                .color(p.text2),
        );
    }
    if let Some(error) = &state.error {
        body = body.push(text(error).size(12).color(p.err));
    }
    for warning in &state.warnings {
        body = body.push(text(warning).size(12).color(p.needs));
    }
    body = body.push(config_picker(state, p));
    body = body.push(config_actions(state, p));
    body = body.push(run::controls(state, p));
    body = body.push(run::prompts(state, p));
    if !state.apps.is_empty() {
        body = body.push(section_title("Output", p));
        body = body.push(run_output(state.output.as_str(), p));
    }
    body = body.push(config_form(state, p));
    body = body.push(remove_prompt(state, p));
    body = body.push(section_title("Breakpoints", p));
    if state.breakpoints.is_empty() {
        body = body.push(
            text("No breakpoints in this checkout.")
                .size(12)
                .color(p.text3),
        );
        if let Some(file) = active_file {
            body = body.push(
                button(text("Add breakpoint on line 1").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| primary(p, s))
                    .on_press(Msg::Files(FilesMsg::DebugToggleBreakpoint(
                        file.to_string(),
                        1,
                    ))),
            );
        }
    } else {
        for (file, points) in &state.breakpoints {
            for point in points {
                body = body.push(breakpoint_row(file, point, p));
            }
        }
    }
    body = body.push(section_title("Call stack", p));
    if state.stack.is_empty() {
        body = body.push(
            text(if state.session.is_some() {
                "Waiting for a pause."
            } else {
                "Start debugging to inspect a paused call stack."
            })
            .size(12)
            .color(p.text3),
        );
    }
    for (index, frame) in state.stack.iter().enumerate() {
        body = body.push(
            button(
                text(format!(
                    "{}  {}:{}",
                    frame.name,
                    frame.file.as_deref().unwrap_or(""),
                    frame.line
                ))
                .size(12),
            )
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::Files(FilesMsg::DebugFrame(index))),
        );
    }
    if let Some(session) = &state.session {
        if session.state == dawsha_debug::model::SessionState::Paused {
            body = body.push(
                row![
                    control_button("Continue", DebugControl::Continue, p),
                    control_button("Step over", DebugControl::StepOver, p),
                    control_button("Step into", DebugControl::StepInto, p),
                    control_button("Step out", DebugControl::StepOut, p),
                    control_button("Stop", DebugControl::Stop, p),
                ]
                .spacing(6)
                .wrap(),
            );
        } else if session.state == dawsha_debug::model::SessionState::Running {
            body = body.push(control_button("Pause", DebugControl::Pause, p));
        }
    }
    body = body.push(section_title("Variables", p));
    for (scope, variables) in &state.scopes {
        body = body.push(
            button(text(scope.name.as_str()).size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::Files(FilesMsg::DebugScope(scope.reference))),
        );
        for variable in variables {
            let mut label = format!("{}: {}", variable.name, variable.value);
            if let Some(kind) = &variable.type_name {
                label.push_str(&format!(" ({kind})"));
            }
            body = body.push(
                button(text(label).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, status| control(p, status, false))
                    .on_press_maybe(
                        (variable.reference > 0)
                            .then_some(Msg::Files(FilesMsg::DebugExpand(variable.reference))),
                    ),
            );
        }
    }
    for (reference, variables) in &state.expanded {
        body = body.push(
            text(format!("Expanded {reference}"))
                .size(11)
                .color(p.text3),
        );
        for variable in variables {
            body = body.push(
                text(format!("  {}: {}", variable.name, variable.value))
                    .size(11)
                    .color(p.text2),
            );
        }
    }
    body = body.push(section_title("Watch", p));
    body = body.push(
        TextInput::new("Add expression", &state.watch_text)
            .padding(7)
            .size(12)
            .on_input(|value| Msg::Files(FilesMsg::DebugWatchText(value))),
    );
    body = body.push(
        button(text("Evaluate").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| primary(p, status))
            .on_press(Msg::Files(FilesMsg::DebugEvaluate)),
    );
    if let Some(result) = &state.watch_result {
        body = body.push(text(result).size(12).color(p.text2));
    }
    body = body.push(section_title("Exceptions", p));
    let filters = if state.exceptions.is_empty() {
        dawsha_debug::model::default_exception_filters()
    } else {
        state.exceptions.clone()
    };
    for filter in filters {
        let id = filter.id.clone();
        body = body.push(
            checkbox(filter.enabled)
                .label(filter.label)
                .size(12)
                .on_toggle(move |_| Msg::Files(FilesMsg::DebugException(id.clone()))),
        );
    }
    container(scrollable(body).height(Length::Fill))
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| surface(p))
        .into()
}

fn run_output(output: &str, p: Palette) -> Element<'static, Msg> {
    let spans: Vec<_> = crate::run_output::parse_ansi(output)
        .into_iter()
        .map(|span| {
            let color = span.color.map_or(p.text2, |rgb| {
                iced::Color::from_rgb8(rgb[0], rgb[1], rgb[2])
            });
            iced::widget::text::Span::<()>::new(span.text).color(color)
        })
        .collect();
    iced::widget::text::Rich::with_spans(spans)
        .size(11)
        .font(iced::Font::MONOSPACE)
        .into()
}

fn control_button(label: &'static str, action: DebugControl, p: Palette) -> Element<'static, Msg> {
    button(text(label).size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| {
            if matches!(action, DebugControl::Stop) {
                danger(p, status)
            } else {
                control(p, status, false)
            }
        })
        .on_press(Msg::Files(FilesMsg::DebugControl(action)))
        .into()
}

fn config_picker<'a>(state: &'a FilesDebugState, p: Palette) -> Element<'a, Msg> {
    let mut items = column![text("Configuration").size(12).color(p.text2)].spacing(5);
    if state.configs.is_empty() {
        items = items.push(
            text("Add a run configuration to start.")
                .size(12)
                .color(p.text3),
        );
    }
    for config in &state.configs {
        let selected = state.selected.as_deref() == Some(config.id.as_str());
        items = items.push(
            button(
                row![
                    text(config.name.as_str()).size(13).color(p.text),
                    text(config.group.as_str()).size(11).color(p.text3)
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding(Padding::from([7.0, 9.0]))
            .on_press(Msg::Files(FilesMsg::DebugSelect(config.id.clone())))
            .style(move |_, _| iced::widget::button::Style {
                background: Some(Background::Color(if selected { p.pop } else { p.raised })),
                border: Border {
                    color: if selected { p.accent } else { p.line },
                    width: 1.0,
                    radius: RADIUS_CONTROL.into(),
                },
                text_color: p.text,
                ..iced::widget::button::Style::default()
            }),
        );
    }
    items.into()
}

fn config_actions(state: &FilesDebugState, p: Palette) -> Element<'static, Msg> {
    let remove = state
        .configs
        .iter()
        .find(|item| Some(&item.id) == state.selected.as_ref() && item.custom);
    let mut actions = row![
        button(text("Add configuration").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| primary(p, s))
            .on_press(Msg::Files(FilesMsg::DebugAdd)),
        button(text("Edit").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
            .on_press(Msg::Files(FilesMsg::DebugEdit)),
        button(text("Detect again").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
            .on_press(Msg::Files(FilesMsg::DebugRead)),
    ]
    .spacing(6);
    if let Some(config) = remove {
        actions = actions.push(
            button(text("Remove").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| danger(p, s))
                .on_press(Msg::Files(FilesMsg::DebugAskRemove(config.id.clone()))),
        );
    }
    actions.wrap().into()
}

fn config_form<'a>(state: &'a FilesDebugState, p: Palette) -> Element<'a, Msg> {
    if state.editing.is_none() && state.config_name.is_empty() {
        return column![].into();
    }
    column![
        section_title(
            if state.editing.is_some() {
                "Edit configuration"
            } else {
                "Add configuration"
            },
            p
        ),
        field("Name", &state.config_name, "name"),
        field("Command", &state.config_command, "command"),
        field("Working folder", &state.config_cwd, "cwd"),
        field("Arguments", &state.config_args, "args"),
        row![
            button(text("Cancel").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(FilesMsg::DebugConfigField(
                    "cancel",
                    String::new()
                ))),
            button(text("Save changes").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| primary(p, s))
                .on_press(Msg::Files(FilesMsg::DebugSave)),
        ]
        .spacing(6)
        .wrap()
    ]
    .spacing(6)
    .into()
}

fn field<'a>(label: &'static str, value: &'a str, key: &'static str) -> Element<'a, Msg> {
    column![
        text(label).size(11),
        TextInput::new(label, value)
            .padding(6)
            .size(12)
            .on_input(move |next| Msg::Files(FilesMsg::DebugConfigField(key, next)))
    ]
    .spacing(3)
    .into()
}

fn remove_prompt<'a>(state: &'a FilesDebugState, p: Palette) -> Element<'a, Msg> {
    let Some((_, name)) = &state.removing else {
        return column![].into();
    };
    column![
        text(format!("Delete {name}?")).size(14).color(p.text),
        text(format!(
            "{name} is removed from .dawsha/run.json. The command it ran is not touched."
        ))
        .size(12)
        .color(p.text2),
        row![
            button(text("Cancel").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(FilesMsg::DebugCancelRemove)),
            button(text(format!("Delete {name}")).size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| danger(p, s))
                .on_press(Msg::Files(FilesMsg::DebugConfirmRemove)),
        ]
        .spacing(6)
        .wrap()
    ]
    .spacing(6)
    .into()
}

fn breakpoint_row<'a>(
    file: &'a str,
    point: &'a dawsha_debug::model::SourceBreakpoint,
    p: Palette,
) -> Element<'a, Msg> {
    row![
        checkbox(point.enabled).size(12).on_toggle({
            let file = file.to_string();
            let line = point.line;
            move |_| Msg::Files(FilesMsg::DebugToggleBreakpoint(file.clone(), line))
        }),
        text(format!("{}:{}", file, point.line))
            .size(12)
            .color(p.text),
        button(text("Remove").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| danger(p, s))
            .on_press(Msg::Files(FilesMsg::DebugRemoveBreakpoint(
                file.to_string(),
                point.line
            ))),
    ]
    .spacing(7)
    .into()
}

fn section_title(label: &'static str, p: Palette) -> Element<'static, Msg> {
    text(label).size(14).color(p.text).into()
}

fn surface(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.surface)),
        text_color: Some(p.text),
        border: Border {
            color: p.line,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..container::Style::default()
    }
}
