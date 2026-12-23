//! The Files run configuration and process controls below the application bar.

use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, Lead, Look};
use iced::widget::row;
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
    let controls: Element<'static, Msg> = controls
        .height(iced::Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .into();
    ui::region(p.chrome, controls)
        .padding([ui::tokens::SP1, ui::tokens::SP5])
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(42.0))
        .into()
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
