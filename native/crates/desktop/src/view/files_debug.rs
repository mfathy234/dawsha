//! The Files screen's Run and Debug configuration, breakpoint and inspection panel.

use crate::app::Msg;
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::theme::{Palette, RADIUS_CONTROL};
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
            body = body.push(button(text("Add breakpoint on line 1").size(12)).on_press(
                Msg::Files(FilesMsg::DebugToggleBreakpoint(file.to_string(), 1)),
            ));
        }
    } else {
        for (file, points) in &state.breakpoints {
            for point in points {
                body = body.push(breakpoint_row(file, point, p));
            }
        }
    }
    body = body.push(section_title("Call stack", p));
    body = body.push(
        text("Start debugging to inspect a paused call stack.")
            .size(12)
            .color(p.text3),
    );
    body = body.push(section_title("Variables", p));
    body = body.push(
        text("Variables appear when execution pauses.")
            .size(12)
            .color(p.text3),
    );
    body = body.push(section_title("Watch", p));
    body = body.push(TextInput::new("Add expression", "").padding(7).size(12));
    body = body.push(section_title("Exceptions", p));
    body = body.push(checkbox(false).label("All exceptions").size(12));
    body = body.push(checkbox(true).label("Uncaught exceptions").size(12));
    container(scrollable(body).height(Length::Fill))
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| surface(p))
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

fn config_actions(state: &FilesDebugState, _p: Palette) -> Element<'static, Msg> {
    let remove = state
        .configs
        .iter()
        .find(|item| Some(&item.id) == state.selected.as_ref() && item.custom);
    let mut actions = row![
        button(text("Add configuration").size(12)).on_press(Msg::Files(FilesMsg::DebugAdd)),
        button(text("Edit").size(12)).on_press(Msg::Files(FilesMsg::DebugEdit)),
        button(text("Detect again").size(12)).on_press(Msg::Files(FilesMsg::DebugRead)),
    ]
    .spacing(6);
    if let Some(config) = remove {
        actions = actions.push(
            button(text("Remove").size(12))
                .on_press(Msg::Files(FilesMsg::DebugAskRemove(config.id.clone()))),
        );
    }
    actions.into()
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
            button(text("Cancel").size(12)).on_press(Msg::Files(FilesMsg::DebugConfigField(
                "cancel",
                String::new()
            ))),
            button(text("Save changes").size(12)).on_press(Msg::Files(FilesMsg::DebugSave)),
        ]
        .spacing(6)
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
            button(text("Cancel").size(12)).on_press(Msg::Files(FilesMsg::DebugCancelRemove)),
            button(text(format!("Delete {name}")).size(12))
                .on_press(Msg::Files(FilesMsg::DebugConfirmRemove)),
        ]
        .spacing(6)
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
        button(text("Remove").size(11)).on_press(Msg::Files(FilesMsg::DebugRemoveBreakpoint(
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
