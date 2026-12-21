//! Run controls and trust or debugger installation prompts for the Files panel.

use super::super::widgets::{control, danger, primary};
use crate::app::Msg;
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::theme::Palette;
use iced::widget::{button, column, row, text};
use iced::{Element, Padding};

/// Draws the selected configuration's run, debug, stop and restart controls.
pub(super) fn controls(state: &FilesDebugState, p: Palette) -> Element<'static, Msg> {
    let can_run = state.selected.is_some() && !state.starting;
    row![
        button(text("Run").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| primary(p, s))
            .on_press_maybe(can_run.then_some(Msg::Files(FilesMsg::DebugRun))),
        button(text("Debug").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
            .on_press_maybe(can_run.then_some(Msg::Files(FilesMsg::DebugStart))),
        button(text("Stop").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| danger(p, s))
            .on_press_maybe((!state.apps.is_empty()).then_some(Msg::Files(FilesMsg::DebugStop))),
        button(text("Restart").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
            .on_press_maybe((!state.apps.is_empty()).then_some(Msg::Files(FilesMsg::DebugRestart))),
    ]
    .spacing(6)
    .wrap()
    .into()
}

/// Draws the named project trust prompt and missing debugger installation prompt.
pub(super) fn prompts<'a>(state: &'a FilesDebugState, p: Palette) -> Element<'a, Msg> {
    let mut prompt = column![].spacing(5);
    if let Some(config) = &state.trust_prompt {
        let history = if config.reason == dawsha_debug::model::TrustReason::Changed {
            "It has changed since it was last trusted."
        } else {
            "It has not been run in this project before."
        };
        prompt = prompt.push(text(format!("Run {}?", config.name)).size(13).color(p.text));
        prompt = prompt.push(text(format!("This configuration is shared through .dawsha/run.json. {history} Check what it will run before you continue.")).size(11).color(p.text2));
        prompt = prompt.push(
            text(format!(
                "{} {}\nWorking folder: {}",
                config.command, config.args, config.cwd
            ))
            .size(11)
            .color(p.text2),
        );
        let environment = if config.env.is_empty() {
            "None".to_string()
        } else {
            config
                .env
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        prompt = prompt.push(
            text(format!("Environment: {environment}"))
                .size(11)
                .color(p.text2),
        );
        prompt = prompt.push(
            row![
                button(text(format!("Trust and run {}", config.name)).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| primary(p, s))
                    .on_press(Msg::Files(FilesMsg::DebugTrust)),
                button(text("Cancel").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::DebugTrustCancel)),
            ]
            .spacing(6)
            .wrap(),
        );
    }
    if let Some(tool) = &state.missing_toolchain {
        let config_name = state
            .pending_config
            .as_ref()
            .and_then(|id| state.configs.iter().find(|config| &config.id == id))
            .map(|config| config.name.as_str())
            .unwrap_or("this configuration");
        prompt = prompt.push(
            text(format!(
                "{} is needed to debug {}.",
                tool.label, config_name
            ))
            .size(12)
            .color(p.text),
        );
        if let Some(progress) = &state.install_progress {
            prompt = prompt.push(text(progress).size(11).color(p.text2));
        }
        prompt = prompt.push(
            row![
                button(text("Install debugger").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| primary(p, s))
                    .on_press(Msg::Files(FilesMsg::DebugInstall)),
                button(text("Cancel install").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::DebugInstallCancel)),
            ]
            .spacing(6)
            .wrap(),
        );
    }
    if let Some((port, owner)) = &state.port_failure {
        let next = if *port == u16::MAX { 1024 } else { port + 1 };
        if let Some(owner) = owner {
            let name = if owner.name.is_empty() {
                format!("process {}", owner.pid)
            } else {
                owner.name.clone()
            };
            if state.confirm_stop_owner {
                prompt = prompt.push(text(format!("{name} (PID {}) is listening on port {port}. Stopping it ends that program and everything it started.", owner.pid)).size(12).color(p.needs));
                prompt = prompt.push(
                    row![
                        button(text(format!("Stop {name} (PID {})", owner.pid)).size(12))
                            .padding(Padding::from([4.0, 10.0]))
                            .style(move |_, s| danger(p, s))
                            .on_press(Msg::Files(FilesMsg::DebugConfirmStopOwner(true))),
                        button(text("Cancel").size(12))
                            .padding(Padding::from([4.0, 10.0]))
                            .style(move |_, s| control(p, s, false))
                            .on_press(Msg::Files(FilesMsg::DebugConfirmStopOwner(false))),
                    ]
                    .spacing(6)
                    .wrap(),
                );
            } else {
                prompt = prompt.push(
                    button(text(format!("Stop {name} (PID {})", owner.pid)).size(12))
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, s| danger(p, s))
                        .on_press(Msg::Files(FilesMsg::DebugStopPortOwner)),
                );
            }
        }
        prompt = prompt.push(
            button(text(format!("Retry on port {next}")).size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(FilesMsg::DebugNextPort)),
        );
    }
    prompt.into()
}
