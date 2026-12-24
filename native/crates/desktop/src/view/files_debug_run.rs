//! Run controls and trust or debugger installation prompts for the Files panel.

use crate::app::Msg;
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row};
use iced::Element;

/// Draws the selected configuration's run, debug, stop and restart controls.
pub(super) fn controls(state: &FilesDebugState, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let can_run = state.selected.is_some() && !state.starting;
    let has_active = state.apps.iter().any(|app| {
        matches!(
            app.status,
            dawsha_debug::model::AppStatus::Building
                | dawsha_debug::model::AppStatus::Starting
                | dawsha_debug::model::AppStatus::Running
                | dawsha_debug::model::AppStatus::Stopping
        )
    });
    row![
        ui::btn(&look, Kind::Primary, "Run")
            .size(Size::Sm)
            .on_press_maybe(can_run.then_some(Msg::Files(FilesMsg::DebugRun))),
        ui::btn(&look, Kind::Default, "Debug")
            .size(Size::Sm)
            .on_press_maybe(can_run.then_some(Msg::Files(FilesMsg::DebugStart))),
        ui::btn(&look, Kind::Default, "Stop")
            .size(Size::Sm)
            .on_press_maybe((!state.apps.is_empty()).then_some(Msg::Files(FilesMsg::DebugStop))),
        ui::btn(&look, Kind::Default, "Stop all")
            .size(Size::Sm)
            .on_press_maybe(has_active.then_some(Msg::Files(FilesMsg::DebugAskStopAll)),),
        ui::btn(&look, Kind::Default, "Restart")
            .size(Size::Sm)
            .on_press_maybe((!state.apps.is_empty()).then_some(Msg::Files(FilesMsg::DebugRestart))),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

/// Draws the named project trust prompt and missing debugger installation prompt.
pub(super) fn prompts<'a>(state: &'a FilesDebugState, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let mut prompt = column![].spacing(ui::tokens::SP2);
    if let Some(config) = &state.trust_prompt {
        let file = state
            .configs
            .iter()
            .find(|item| item.id == config.config_id && !item.custom)
            .map_or(".dawsha/run.json", |item| item.source.as_str());
        let history = if config.reason == dawsha_debug::model::TrustReason::Changed {
            "It has changed since it was last trusted."
        } else {
            "It has not been run in this project before."
        };
        let mut card = column![
            ui::tc(&look, Role::CardTitle, Ink::Text, format!("Run {}?", config.name)),
            ui::tc(&look, Role::Body, Ink::Text2, format!("This configuration is shared through {file}. {history} Check what it will run before you continue.")),
            ui::tc(&look, Role::MonoSm, Ink::Text2, format!("{} {}\nWorking folder: {}", config.command, config.args, config.cwd)),
        ].spacing(ui::tokens::SP2);
        let environment = if config.env.is_empty() {
            "None".to_owned()
        } else {
            config
                .env
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        card = card.push(ui::tc(
            &look,
            Role::MonoSm,
            Ink::Text2,
            format!("Environment: {environment}"),
        ));
        card = card.push(
            row![
                ui::btn(
                    &look,
                    Kind::Primary,
                    format!("Trust and run {}", config.name)
                )
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugTrust)),
                ui::btn(&look, Kind::Default, "Cancel")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::DebugTrustCancel)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
        prompt = prompt.push(ui::card(&look, card));
    }
    if let Some(tool) = &state.missing_toolchain {
        let config_name = state
            .pending_config
            .as_ref()
            .and_then(|id| state.configs.iter().find(|config| &config.id == id))
            .map(|config| config.name.as_str())
            .unwrap_or("this configuration");
        let mut card = column![ui::tc(
            &look,
            Role::Body,
            Ink::Text,
            format!("{} is needed to debug {}.", tool.label, config_name)
        )]
        .spacing(ui::tokens::SP2);
        if let Some(progress) = &state.install_progress {
            card = card.push(ui::tc(&look, Role::Secondary, Ink::Text2, progress.clone()));
        }
        card = card.push(
            row![
                ui::btn(&look, Kind::Primary, "Install debugger")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::DebugInstall)),
                ui::btn(&look, Kind::Default, "Cancel install")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::DebugInstallCancel)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
        prompt = prompt.push(ui::card(&look, card));
    }
    if let Some((port, owner)) = &state.port_failure {
        let next = if *port == u16::MAX { 1024 } else { port + 1 };
        if let Some(owner) = owner {
            let name = if owner.name.is_empty() {
                format!("process {}", owner.pid)
            } else {
                owner.name.clone()
            };
            let note = format!("{name} (PID {}) is listening on port {port}. Stopping it ends that program and everything it started.", owner.pid);
            if !state.confirm_stop_owner {
                prompt = prompt.push(ui::callout(
                    &look,
                    ui::Severity::Warning,
                    note,
                    Some(
                        ui::btn(
                            &look,
                            Kind::DangerQuiet,
                            format!("Stop {name} (PID {})", owner.pid),
                        )
                        .size(Size::Sm)
                        .on_press(Msg::Files(FilesMsg::DebugStopPortOwner))
                        .into(),
                    ),
                ));
            }
        }
        prompt = prompt.push(
            ui::btn(&look, Kind::Default, format!("Retry on port {next}"))
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugNextPort)),
        );
    }
    prompt.into()
}

/// Says what became of files saved under a running app: apply them by restarting, or what Hot Reload did.
pub(super) fn restarts<'a>(state: &'a FilesDebugState, look: &Look) -> Option<Element<'a, Msg>> {
    let mut notices = column![].spacing(ui::tokens::SP2);
    let mut any = false;
    for app in state.apps.iter().filter(|app| {
        app.restart_needed
            && app.mode == dawsha_debug::model::RunMode::Debug
            && !state.restart_later.contains(&app.id)
    }) {
        let actions = row![
            ui::btn(look, Kind::Primary, "Restart now")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugRestartApp(app.id.clone()))),
            ui::btn(look, Kind::Ghost, "Later")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::DebugRestartLater(app.id.clone()))),
        ]
        .spacing(ui::tokens::SP2);
        any = true;
        notices = notices.push(ui::callout_stacked(
            look,
            ui::Severity::Warning,
            format!(
                "Restart to apply. You saved a file while debugging {}. These changes cannot be applied to a running debug session.",
                app.name
            ),
            actions.into(),
        ));
    }
    for app in state
        .apps
        .iter()
        .filter(|app| app.mode == dawsha_debug::model::RunMode::Hot)
    {
        let address = app
            .url
            .as_ref()
            .map_or_else(String::new, |url| format!(" on {url}"));
        any = true;
        notices = notices.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            format!(
                "{} runs with dotnet watch and no debugger, so breakpoints are off. Saved edits apply to the running app{address}. It is a separate mode from debugging.",
                app.name
            ),
        ));
    }
    if let Some(report) = &state.hot {
        let severity = if report.outcome == dawsha_debug::model::HotOutcome::CannotApply {
            ui::Severity::Warning
        } else {
            ui::Severity::Info
        };
        any = true;
        notices = notices.push(ui::callout(look, severity, hot_line(report), None));
    }
    any.then(|| notices.into())
}

/// The sentence for the latest Hot Reload report.
pub(super) fn hot_line(report: &dawsha_debug::model::HotReloadEvent) -> String {
    use dawsha_debug::model::HotOutcome;
    let head = match report.outcome {
        HotOutcome::Applied => "Hot Reload applied",
        HotOutcome::CannotApply => "Hot Reload cannot apply this change",
        HotOutcome::Building => "Hot Reload is building",
    };
    if report.message.is_empty() {
        head.to_string()
    } else {
        format!("{head}: {}", report.message)
    }
}
