//! The Files run configuration and process controls below the application bar, what is running and the list of it.

use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, Anchor, IconSize, Ink, Kind, Lead, Look, Role, Size};
use dawsha_debug::model::{AppStatus, RunApp, RunMode};
use iced::widget::{container, row, Space};
use iced::Element;

/// Draws the selected run configuration and the controls backed by the debug runtime.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let selected = app.files.debug.selected.as_deref();
    let picker_label = app
        .files
        .debug
        .configs
        .iter()
        .find(|config| Some(config.id.as_str()) == selected)
        .map_or("No run configuration", |config| config.name.as_str());
    let picker = ui::run_config_picker(
        &look,
        picker_label,
        app.files.debug.picker_open,
        Msg::Files(FilesMsg::DebugPickerToggle),
    );
    let mut controls = row![].spacing(ui::tokens::SP2);
    if let Some(pane) = app.panes.get(app.focused) {
        controls = controls.push(
            ui::btn(
                &look,
                ui::Kind::Ghost,
                format!("Back to {}", ui::dialog::shorten(&pane.name, 28)),
            )
            .icon(ui::icons::CHEVRON_LEFT)
            .on_press(Msg::Files(FilesMsg::Shell(
                crate::files_shell::ShellMsg::BackToSession(app.focused),
            ))),
        );
    }
    controls = controls.push(picker);
    let ready = app.files.debug.selected.is_some() && !app.files.debug.starting;
    let hot_ready = app
        .files
        .debug
        .configs
        .iter()
        .find(|config| Some(config.id.as_str()) == app.files.debug.selected.as_deref())
        .is_some_and(|config| config.can_hot)
        && !app.files.debug.starting;
    controls = controls
        .push(ui::run_button(
            &look,
            true,
            ui::icons::PLAY,
            "Run",
            ready.then_some(Msg::Files(FilesMsg::DebugRun)),
        ))
        .push(ui::run_button(
            &look,
            false,
            ui::files_icons::BUG,
            "Debug",
            ready.then_some(Msg::Files(FilesMsg::DebugStart)),
        ))
        .push(ui::run_button(
            &look,
            false,
            ui::files_icons::LIGHTNING,
            "Hot Reload",
            hot_ready.then_some(Msg::Files(FilesMsg::DebugHot)),
        ));
    controls = controls.push(status(app, &look));
    let controls: Element<'_, Msg> = controls
        .height(iced::Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .into();
    ui::region(p.chrome, controls)
        .padding([ui::tokens::SP1, ui::tokens::SP5])
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(42.0))
        .into()
}

/// The apps that have not exited, oldest first.
fn live(app: &App) -> Vec<&RunApp> {
    app.files
        .debug
        .apps
        .iter()
        .filter(|run| {
            matches!(
                run.status,
                AppStatus::Building
                    | AppStatus::Starting
                    | AppStatus::Running
                    | AppStatus::Stopping
            )
        })
        .collect()
}

fn elapsed(started_at: i64) -> String {
    let seconds =
        (i64::try_from(crate::services_ui::now_millis()).unwrap_or(0) - started_at).max(0) / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{kept}\u{2026}")
}

/// Under these widths the address and then the running time leave the bar; the list of running apps keeps both.
const URL_FROM: f32 = 600.0;
const TIME_FROM: f32 = 420.0;

/// What the latest running app is doing, with the ways to restart and stop it.
fn status<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let running = live(app);
    let Some(last) = running.last().copied() else {
        return Space::new().width(iced::Length::Fill).into();
    };
    let (look, count) = (*look, running.len());
    iced::widget::responsive(move |size| parts_of(last, count, size.width, &look))
        .height(iced::Length::Shrink)
        .into()
}

fn parts_of<'a>(last: &'a RunApp, count: usize, width: f32, look: &Look) -> Element<'a, Msg> {
    let building = last.status == AppStatus::Building;
    let mode = if building {
        "Building"
    } else {
        match last.mode {
            RunMode::Run => "Running",
            RunMode::Debug => "Debugging",
            RunMode::Hot => "Hot Reload",
        }
    };
    let link = |label: String, message: FilesMsg| {
        ui::btn(look, Kind::Ghost, label)
            .size(Size::Sm)
            .on_press(Msg::Files(message))
    };
    let mut parts = row![
        container(ui::fit_line(
            look,
            Role::Label,
            Ink::Text,
            last.name.clone()
        ))
        .width(iced::Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, mode),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::alignment::Vertical::Center)
    .width(iced::Length::Fill);
    if let Some(url) = last.url.as_ref().filter(|_| width >= URL_FROM) {
        parts = parts.push(link(short(url, 34), FilesMsg::DebugOpenUrl(url.clone())));
    }
    if width >= TIME_FROM {
        parts = parts.push(ui::tc(
            look,
            Role::MonoSm,
            Ink::Text3,
            elapsed(last.started_at),
        ));
    }
    if last.restart_needed && last.mode == RunMode::Debug {
        parts = parts.push(link(
            "Restart to apply".to_string(),
            FilesMsg::DebugRestartApp(last.id.clone()),
        ));
    }
    if count > 1 {
        parts = parts.push(link(
            format!("{count} running"),
            FilesMsg::DebugRunningToggle,
        ));
    }
    if !building {
        parts = parts.push(ui::icon_btn(
            look,
            ui::files_icons::RESTART,
            "Restart (Ctrl+Shift+F5)",
            IconSize::Md,
            false,
            Some(Msg::Files(FilesMsg::DebugRestartApp(last.id.clone()))),
        ));
    }
    parts
        .push(ui::icon_btn(
            look,
            ui::files_icons::STOP,
            "Stop (Shift+F5)",
            IconSize::Md,
            false,
            Some(Msg::Files(FilesMsg::DebugStopApp(last.id.clone()))),
        ))
        .into()
}

/// The list of running apps: each one's address, output, restart and stop.
pub(super) fn running<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let item = |label: String, message: FilesMsg| {
        ui::menu_item(
            look,
            Lead::None,
            label,
            None,
            false,
            Some(Msg::Files(message)),
        )
    };
    let mut items = Vec::new();
    for run in live(app) {
        items.push(ui::menu_group(look, short(&run.name, 36)));
        if let Some(url) = &run.url {
            items.push(item(short(url, 36), FilesMsg::DebugOpenUrl(url.clone())));
        }
        items.push(item(
            "Open output".to_string(),
            FilesMsg::DebugShowOutput(run.id.clone()),
        ));
        items.push(item(
            "Restart".to_string(),
            FilesMsg::DebugRestartApp(run.id.clone()),
        ));
        items.push(item(
            "Stop".to_string(),
            FilesMsg::DebugStopApp(run.id.clone()),
        ));
        items.push(ui::menu_separator(look));
    }
    items.push(item("Stop all".to_string(), FilesMsg::DebugAskStopAll));
    ui::popup_layer(
        ui::menu(look, 300.0, items),
        Anchor::TopEnd(12.0),
        Msg::Files(FilesMsg::DebugRunningToggle),
    )
}

/// Draws the configuration menu over the Files screen.
pub(super) fn picker(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let selected = app.files.debug.selected.as_deref();
    let mut items = Vec::new();
    for config in &app.files.debug.configs {
        items.push(ui::menu_item(
            &look,
            Lead::Icon(ui::icons::PLAY),
            config.name.clone(),
            None,
            selected == Some(config.id.as_str()),
            Some(Msg::Files(FilesMsg::DebugSelect(config.id.clone()))),
        ));
    }
    if items.is_empty() {
        items.push(ui::menu_item(
            &look,
            Lead::Icon(ui::icons::SETTINGS),
            "No run configuration",
            None,
            false,
            None,
        ));
    }
    ui::menu(&look, 260.0, items)
}
