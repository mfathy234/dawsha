//! The Files run configuration and process controls below the application bar.

use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Size, Tone};
use iced::widget::row;
use iced::Element;

/// Draws the selected run configuration and the controls backed by the debug runtime.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut controls = row![].spacing(ui::tokens::SP2);
    if app.files.debug.configs.is_empty() {
        controls = controls.push(ui::t(&look, Role::Secondary, "No run configuration"));
    } else {
        for config in &app.files.debug.configs {
            controls = controls.push(
                ui::chip(
                    &look,
                    if app.files.debug.selected.as_deref() == Some(config.id.as_str()) {
                        Tone::Accent
                    } else {
                        Tone::Muted
                    },
                    config.name.clone(),
                )
                .on_press(Msg::Files(FilesMsg::DebugSelect(config.id.clone()))),
            );
        }
    }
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
        .push(
            ui::btn(&look, Kind::Primary, "Run")
                .size(Size::Sm)
                .on_press_maybe(ready.then_some(Msg::Files(FilesMsg::DebugRun))),
        )
        .push(
            ui::btn(&look, Kind::Default, "Debug")
                .size(Size::Sm)
                .on_press_maybe(ready.then_some(Msg::Files(FilesMsg::DebugStart))),
        )
        .push(
            ui::btn(&look, Kind::Default, "Hot Reload")
                .size(Size::Sm)
                .on_press_maybe(hot_ready.then_some(Msg::Files(FilesMsg::DebugHot))),
        );
    ui::region(p.chrome, controls.wrap())
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(42.0))
        .into()
}
